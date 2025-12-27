//! 环形缓冲区模块
//!
//! 无锁线程安全的音频数据缓冲

use crossbeam::queue::ArrayQueue;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// 环形缓冲区
pub struct RingBuffer {
    queue: ArrayQueue<Vec<f32>>,
    pool: ArrayQueue<Vec<f32>>,
    buffer_size: usize,
    dropped_count: AtomicUsize,
}

impl RingBuffer {
    /// 创建新的环形缓冲区
    pub fn new(capacity: usize, buffer_size: usize) -> Self {
        let queue = ArrayQueue::new(capacity);
        let pool = ArrayQueue::new(capacity);

        // 预分配缓冲区
        for _ in 0..capacity {
            let _ = pool.push(Vec::with_capacity(buffer_size));
        }

        Self {
            queue,
            pool,
            buffer_size,
            dropped_count: AtomicUsize::new(0),
        }
    }

    /// 推送数据（生产者）
    pub fn push(&self, data: &[f32]) -> bool {
        // 尝试从对象池获取缓冲区
        let mut buffer = self.pool.pop().unwrap_or_else(|| Vec::with_capacity(self.buffer_size));
        
        buffer.clear();
        buffer.extend_from_slice(data);

        match self.queue.push(buffer) {
            Ok(_) => true,
            Err(buffer) => {
                // 队列满了，回收缓冲区并记录丢弃
                let _ = self.pool.push(buffer);
                self.dropped_count.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }

    /// 弹出数据（消费者）
    pub fn pop(&self) -> Option<Vec<f32>> {
        self.queue.pop()
    }

    /// 回收 Vec 到对象池
    pub fn recycle(&self, mut buffer: Vec<f32>) {
        buffer.clear();
        let _ = self.pool.push(buffer);
    }

    /// 获取当前队列长度
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// 检查队列是否为空
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// 获取丢弃的数据块数量
    pub fn dropped_count(&self) -> usize {
        self.dropped_count.load(Ordering::Relaxed)
    }

    /// 清空队列
    pub fn clear(&self) {
        while let Some(buffer) = self.queue.pop() {
            let _ = self.pool.push(buffer);
        }
    }

    /// 重置丢弃计数
    pub fn reset_dropped_count(&self) {
        self.dropped_count.store(0, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_push_pop() {
        let buffer = RingBuffer::new(10, 100);
        
        let data = vec![1.0, 2.0, 3.0];
        assert!(buffer.push(&data));
        
        let popped = buffer.pop().unwrap();
        assert_eq!(popped, data);
    }

    #[test]
    fn test_buffer_full() {
        let buffer = RingBuffer::new(2, 10);
        
        assert!(buffer.push(&[1.0]));
        assert!(buffer.push(&[2.0]));
        assert!(!buffer.push(&[3.0])); // 队列满
        
        assert_eq!(buffer.dropped_count(), 1);
    }

    #[test]
    fn test_recycle() {
        let buffer = RingBuffer::new(5, 100);
        
        buffer.push(&[1.0, 2.0]);
        let popped = buffer.pop().unwrap();
        buffer.recycle(popped);
        
        // 回收后可以继续使用
        buffer.push(&[3.0, 4.0]);
        assert_eq!(buffer.pop().unwrap(), vec![3.0, 4.0]);
    }
}
