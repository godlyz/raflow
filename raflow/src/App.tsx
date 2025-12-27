import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useSettingsStore } from './store';
import { VolumeBar, EngineStatus, PermissionGuide } from './components';
import { SettingsPanel } from './components/SettingsPanel';
import type { EngineType, EngineState } from './components';
import './App.css';

function App() {
  // 使用本地 state 替代 store（调试用）
  const [partial, setPartial] = useState('');
  const [committed, setCommitted] = useState<string[]>([]);
  const [recordingState, setRecordingState] = useState<'idle' | 'recording' | 'processing'>('idle');
  const [audioLevel, setAudioLevel] = useState(0);

  const { elevenlabsApiKey, preferredEngine, setPreferredEngine } = useSettingsStore();

  // 引擎状态
  const [currentEngine, setCurrentEngine] = useState<EngineType>('whisper');
  const [engineState, setEngineState] = useState<EngineState>('idle');
  const [isOnline, setIsOnline] = useState(navigator.onLine);
  const [showPermissionGuide, setShowPermissionGuide] = useState(false);
  const [showSettings, setShowSettings] = useState(false);

  // 监听网络状态
  useEffect(() => {
    const handleOnline = () => setIsOnline(true);
    const handleOffline = () => setIsOnline(false);
    
    window.addEventListener('online', handleOnline);
    window.addEventListener('offline', handleOffline);
    
    return () => {
      window.removeEventListener('online', handleOnline);
      window.removeEventListener('offline', handleOffline);
    };
  }, []);

  // 轮询音量（代替事件监听）
  useEffect(() => {
    let intervalId: number | null = null;
    
    if (recordingState === 'recording') {
      intervalId = window.setInterval(async () => {
        try {
          const level = await invoke<number>('get_audio_level');
          setAudioLevel(level * 100);
        } catch (e) {
          console.error('Failed to get audio level:', e);
        }
      }, 100); // 每 100ms 轮询一次
    }
    
    return () => {
      if (intervalId) {
        clearInterval(intervalId);
      }
    };
  }, [recordingState]);

  // 轮询获取转写结果和录音状态（替代事件监听，因为 Tauri 2.x 事件问题）
  useEffect(() => {
    let intervalId: number | null = null;
    
    // 无论是否录音都轮询
    intervalId = window.setInterval(async () => {
      try {
        // 同步录音状态（支持快捷键触发）
        const state = await invoke<string>('get_recording_state');
        setRecordingState(state as 'idle' | 'recording' | 'processing');
        
        // 获取最终转写结果
        const transcript = await invoke<string | null>('get_transcript');
        if (transcript) {
          console.log('Got transcript:', transcript);
          setCommitted(prev => [...prev, transcript]);
          
          // 使用替换模式注入最终结果
          try {
            await invoke('inject_text_replace', { text: transcript, isFinal: true });
            console.log('Final text injected (replace mode)');
          } catch (e) {
            console.error('Text injection failed:', e);
          }
          
          setPartial('');
        }
        
        // 获取部分转写结果并实时注入（替换模式）
        const partialText = await invoke<string | null>('get_partial_transcript');
        if (partialText) {
          console.log('Got partial:', partialText);
          setPartial(partialText);
          
          // 使用替换模式注入部分结果（会删除之前的内容再输入新的）
          try {
            await invoke('inject_text_replace', { text: partialText, isFinal: false });
            console.log('Partial text injected (replace mode)');
          } catch (e) {
            console.error('Partial injection failed:', e);
          }
        }
      } catch (e) {
        console.error('Polling error:', e);
      }
    }, 500); // 每 500ms 轮询一次
    
    return () => {
      if (intervalId) {
        clearInterval(intervalId);
      }
    };
  }, []);

  // 监听全局快捷键事件
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    
    const setupHotkeyListener = async () => {
      const { listen } = await import('@tauri-apps/api/event');
      unlisten = await listen('hotkey_toggle', async () => {
        console.log('Hotkey triggered!');
        try {
          await invoke('toggle_recording');
          const state = await invoke<string>('get_recording_state');
          console.log('Hotkey toggle, new state:', state);
          setRecordingState(state as 'idle' | 'recording' | 'processing');
        } catch (e) {
          console.error('Hotkey toggle failed:', e);
        }
      });
      console.log('Hotkey listener registered');
    };
    
    setupHotkeyListener();
    
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  // 切换录音
  const handleToggleRecording = async () => {
    console.log('handleToggleRecording called');
    
    try {
      // 调用后端
      await invoke('toggle_recording');
      
      // 从后端获取真实状态
      const state = await invoke<string>('get_recording_state');
      console.log('Backend state:', state);
      
      const newState = state as 'idle' | 'recording' | 'processing';
      setRecordingState(newState);
      
      // 更新引擎信息
      if (newState === 'recording') {
        setEngineState('connected');
        // 重置注入状态
        await invoke('reset_injection_state');
      } else {
        setEngineState('idle');
        setAudioLevel(0);
      }
    } catch (error) {
      console.error('Toggle recording failed:', error);
    }
  };

  // 切换引擎
  const handleEngineSwitch = () => {
    const newEngine = preferredEngine === 'elevenlabs' ? 'whisper' : 'elevenlabs';
    setPreferredEngine(newEngine);
    setCurrentEngine(newEngine === 'elevenlabs' && elevenlabsApiKey ? 'elevenlabs' : 'whisper');
  };

  // 权限引导完成
  const handlePermissionComplete = () => {
    setShowPermissionGuide(false);
  };

  // 显示权限引导
  if (showPermissionGuide) {
    return (
      <div className="app-container">
        <PermissionGuide onComplete={handlePermissionComplete} />
      </div>
    );
  }

  return (
    <div className="app-container">
      {/* 设置按钮 */}
      <button className="settings-btn" onClick={() => setShowSettings(true)}>
        ⚙️
      </button>

      {/* 引擎状态 */}
      <EngineStatus
        currentEngine={currentEngine}
        engineState={engineState}
        isOnline={isOnline}
        onEngineSwitch={handleEngineSwitch}
      />

      {/* 音量条 - 直接传入 true 测试 */}
      <VolumeBar
        level={audioLevel}
        isRecording={recordingState === 'recording'}
      />
      


      {/* 实时转写区域 */}
      <div className="transcript-area">
        {committed.length === 0 && !partial ? (
          <span className="placeholder">点击下方按钮开始录音...</span>
        ) : (
          <>
            {committed.map((text, index) => (
              <span key={index} className="committed">{text} </span>
            ))}
            {partial && <span className="partial">{partial}</span>}
          </>
        )}
      </div>

      {/* 控制按钮 */}
      <button 
        className={`record-button ${recordingState === 'recording' ? 'recording' : ''}`}
        onClick={handleToggleRecording}
      >
        {recordingState === 'recording' ? '⏹ 停止' : '🎙 开始录音'}
      </button>

      {/* 清除和复制按钮 */}
      <div style={{ display: 'flex', gap: '10px', marginTop: '10px' }}>
        <button 
          style={{ padding: '8px 16px', fontSize: '12px', background: 'rgba(255,255,255,0.1)', border: '1px solid rgba(255,255,255,0.2)', borderRadius: '6px', color: '#fff', cursor: 'pointer' }}
          onClick={async () => {
            const text = committed.join(' ');
            if (text) {
              try {
                await navigator.clipboard.writeText(text);
                alert('已复制到剪贴板！');
              } catch (e) {
                console.error('Copy failed:', e);
                alert('复制失败');
              }
            } else {
              alert('没有内容可复制');
            }
          }}
        >
          📋 复制
        </button>
        <button 
          style={{ padding: '8px 16px', fontSize: '12px', background: 'rgba(255,255,255,0.1)', border: '1px solid rgba(255,255,255,0.2)', borderRadius: '6px', color: '#fff', cursor: 'pointer' }}
          onClick={() => {
            setCommitted([]);
            setPartial('');
          }}
          disabled={committed.length === 0 && !partial}
        >
          🗑 清除
        </button>
      </div>

      {/* 快捷键提示 */}
      <div className="hotkey-hint">
        按 <kbd>⌘</kbd> + <kbd>Shift</kbd> + <kbd>\</kbd> 快速切换
      </div>

      {/* 设置面板 */}
      {showSettings && (
        <SettingsPanel onClose={() => setShowSettings(false)} />
      )}
    </div>
  );
}

export default App;
