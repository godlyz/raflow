# RAFlow v3.0 SDK 模块化重构实施计划

> 基于 v2.0 深度设计 (0004-design.md) 与 v3.0 需求 (RAFlow.md) 的全面改进
> 版本: 3.0.0
> 日期: 2025-12-21
> 状态: 规划中

---

## 文档说明

本计划文档基于对 RAFlow v2.0 实际实现的深度分析 (`0004-design.md`) 以及 v3.0 的改进需求 (`RAFlow.md`)，制定了一份**全面的 SDK 模块化重构计划**。目标是解决 v2.0 的已知限制，并引入混合动力转写能力、智能注入策略和更灵活的音频处理管道。

---

## 目录

1. [项目概览](#1-项目概览)
2. [v2.0 现状与问题分析](#2-v20-现状与问题分析)
3. [v3.0 改进目标](#3-v30-改进目标)
4. [SDK 模块化架构设计](#4-sdk-模块化架构设计)
5. [详细实施计划](#5-详细实施计划)
6. [验证计划](#6-验证计划)
7. [风险评估与缓解策略](#7-风险评估与缓解策略)
8. [里程碑与时间表](#8-里程碑与时间表)

---

## 1. 项目概览

### 1.1 项目定位

RAFlow v3.0 是一个桌面级实时语音听写工具，核心逻辑为：

```
热键唤醒 -> 语音采集与处理 -> 多引擎转写 (ASR) -> 智能文本注入
```

### 1.2 核心价值主张

| 能力 | v2.0 | v3.0 目标 |
|------|------|----------|
| **输入方式** | 热键录音 | 热键 + VAD 自动检测 |
| **转写引擎** | ElevenLabs 云端 | 云端 + Whisper 本地混合 |
| **采样率** | 固定 48kHz | 自适应（支持 16k/44.1k/48k/96k） |
| **注入策略** | 键盘 + 剪贴板 | 三级策略（L1/L2/L3） |
| **稳定性** | 部分应用失效 | 全场景覆盖 |

### 1.3 技术栈（v3.0 升级）

```mermaid
mindmap
  root((RAFlow v3.0 技术栈))
    Tauri Core
      Tauri 2.1.0+
      Rust 2024 Edition
      Tokio 异步运行时
    音频 SDK (AudioCore)
      cpal 0.16+ 跨平台采集
      nnnoiseless 降噪
      rubato 自适应重采样
      Silero VAD (ort ONNX)
    转写 SDK (ASRProvider)
      ElevenLabs WebSocket
      whisper-rs 本地模型
      统一 Provider Trait
    注入 SDK (SuperInjector)
      enigo 键盘模拟
      accesskit UI自动化
      剪贴板保护恢复
    前端
      React 19
      Zustand 5.0
      Tailwind CSS 4
      TypeScript 5.8
```

---

## 2. v2.0 现状与问题分析

### 2.1 已实现功能（0004-design.md 总结）

✅ **三层架构**：表现层（React + Zustand）→ 应用层（AppController + Channel）→ 领域层（Audio/Network/Input 模块）

✅ **Channel 模式状态管理**：避免锁竞争，实现无锁并发

✅ **音频处理管道**：cpal 采集 → RingBuffer → nnnoiseless 降噪 → 重采样 → 网络发送

✅ **WebSocket 实时通信**：ElevenLabs Scribe v2 协议，支持 partial/committed 消息

✅ **文本注入**：键盘模拟 + 剪贴板策略，黑名单保护

### 2.2 已知限制（需 v3.0 解决）

```mermaid
graph LR
    subgraph "音频处理限制"
        A1[❌ 固定 48kHz 采样率]
        A2[❌ RNNoise 帧大小固定 480]
        A3[❌ 无精准 VAD，依赖能量检测]
    end

    subgraph "转写限制"
        B1[❌ 仅支持云端 ElevenLabs]
        B2[❌ 无离线能力]
        B3[❌ 网络断开无降级方案]
    end

    subgraph "注入限制"
        C1[❌ 部分应用（终端）注入失败]
        C2[❌ Accessibility 权限引导不完善]
        C3[❌ 无 UI 自动化层支持]
    end

    A1 --> A1_fix[v3.0: rubato 自适应重采样]
    A3 --> A3_fix[v3.0: Silero VAD ONNX]
    B1 --> B1_fix[v3.0: whisper-rs 本地模型]
    C1 --> C1_fix[v3.0: 三级注入策略 L1/L2/L3]
```

---

## 3. v3.0 改进目标

### 3.1 目标矩阵

| 优先级 | 目标 | 描述 | 成功标准 |
|--------|------|------|----------|
| P0 | 采样率自适应 | 支持 16k/44.1k/48k/96k 自动转换 | 所有设备正常工作 |
| P0 | Silero VAD | 精准人声检测替代能量阈值 | VAD 准确率 > 95% |
| P0 | 本地 Whisper | whisper-rs 离线转写 | 无网络可用 |
| P1 | 三级注入策略 | L1(UI自动化)/L2(剪贴板)/L3(按键) | 终端注入成功 |
| P1 | 权限自检引导 | macOS Accessibility 引导 | 首次启动引导完成 |
| P2 | 转写引擎自动切换 | 网络断开自动切本地 | 切换延迟 < 500ms |

### 3.2 架构演进图

```mermaid
graph TB
    subgraph "v2.0 架构"
        direction LR
        V2_Audio[AudioManager<br/>固定 48kHz] --> V2_Net[NetworkManager<br/>仅 ElevenLabs]
        V2_Net --> V2_Inject[TextInjector<br/>键盘/剪贴板]
    end

    subgraph "v3.0 架构"
        direction LR
        V3_Audio[AudioCore SDK<br/>自适应采样 + VAD] --> V3_ASR[ASRProvider SDK<br/>云端/本地混合]
        V3_ASR --> V3_Inject[SuperInjector SDK<br/>L1/L2/L3 策略]
    end

    V2_Audio -.->|升级| V3_Audio
    V2_Net -.->|升级| V3_ASR
    V2_Inject -.->|升级| V3_Inject

    style V3_Audio fill:#51cf66
    style V3_ASR fill:#4ecdc4
    style V3_Inject fill:#feca57
```

---

## 4. SDK 模块化架构设计

### 4.1 模块 A：AudioCore SDK

**职责**：音频采集、降噪、VAD 检测、重采样

```mermaid
graph TB
    subgraph "AudioCore SDK"
        Capture[AudioCapture<br/>cpal 采集] --> Denoise[AudioProcessor<br/>nnnoiseless 降噪]
        Denoise --> VAD[VoiceDetector<br/>Silero VAD ONNX]
        VAD --> Resample[AudioResampler<br/>rubato 自适应]
        Resample --> Output[PCM 16kHz i16<br/>输出到 ASRProvider]
    end

    Mic[麦克风<br/>任意采样率] --> Capture
    Output --> ASR[ASRProvider SDK]

    style Capture fill:#ff6b6b
    style VAD fill:#feca57
    style Resample fill:#48dbfb
```

**关键接口定义**：

```rust
// src-tauri/src/audio_core/mod.rs

/// 音频核心 SDK 配置
pub struct AudioCoreConfig {
    pub input_device: Option<String>,  // 指定输入设备，None 为默认
    pub target_sample_rate: u32,       // 目标采样率（16000）
    pub enable_denoise: bool,          // 启用降噪
    pub enable_vad: bool,              // 启用 VAD
    pub vad_threshold: f32,            // VAD 触发阈值（0.5）
    pub silence_duration_ms: u64,      // 静音结束时长（2000ms）
}

/// 音频事件
pub enum AudioEvent {
    VoiceStart,                    // VAD 检测到语音开始
    VoiceEnd,                      // VAD 检测到静音超时
    AudioData(Vec<i16>),           // PCM 16kHz i16 数据
    Level(f32),                    // 音量等级 0-1
}

/// 音频核心 SDK
pub struct AudioCore {
    config: AudioCoreConfig,
    event_tx: mpsc::Sender<AudioEvent>,
}

impl AudioCore {
    pub fn new(config: AudioCoreConfig, event_tx: mpsc::Sender<AudioEvent>) -> Result<Self>;
    pub fn start(&mut self) -> Result<()>;
    pub fn stop(&mut self) -> Result<()>;
    pub fn list_devices() -> Result<Vec<AudioDevice>>;
}
```

**升级重点**：

| 组件 | v2.0 | v3.0 |
|------|------|------|
| 采样率 | 固定 48kHz | rubato 自适应 |
| VAD | 能量检测 | Silero ONNX |
| 帧处理 | 固定 480 | 动态适配 |

---

### 4.2 模块 B：ASRProvider SDK

**职责**：统一转写接口，支持多后端切换

```mermaid
graph TB
    subgraph "ASRProvider SDK"
        Trait[TranscriptionProvider Trait]
        
        Trait --> EL[ElevenLabsProvider<br/>WebSocket 云端]
        Trait --> WH[WhisperProvider<br/>whisper-rs 本地]
        
        Engine[ASREngine<br/>路由决策] --> Trait
    end

    Audio[AudioCore 输出] --> Engine
    Engine --> Events[TranscriptionEvent<br/>Partial/Final]

    style Engine fill:#4ecdc4
    style EL fill:#48dbfb
    style WH fill:#a29bfe
```

**关键接口定义**：

```rust
// src-tauri/src/asr_provider/mod.rs

/// 转写事件
pub enum TranscriptionEvent {
    Partial { text: String, timestamp_ms: u64 },
    Final { text: String, confidence: f32 },
    Error { message: String },
}

/// 转写提供者特征（策略模式）
#[async_trait]
pub trait TranscriptionProvider: Send + Sync {
    /// 初始化/连接
    async fn start(&mut self) -> Result<()>;
    
    /// 推送音频数据
    async fn push_audio(&mut self, data: &[i16]) -> Result<()>;
    
    /// 结束当前会话
    async fn end_session(&mut self) -> Result<()>;
    
    /// 获取事件接收端
    fn event_receiver(&self) -> mpsc::Receiver<TranscriptionEvent>;
    
    /// 检查是否可用
    fn is_available(&self) -> bool;
}

/// ASR 引擎（路由器）
pub struct ASREngine {
    primary: Box<dyn TranscriptionProvider>,   // 主引擎（云端）
    fallback: Option<Box<dyn TranscriptionProvider>>,  // 备用（本地）
    auto_switch: bool,
}

impl ASREngine {
    pub fn new(config: ASRConfig) -> Self;
    pub async fn push_audio(&mut self, data: &[i16]) -> Result<()>;
    pub fn on_event<F>(&self, callback: F) where F: Fn(TranscriptionEvent);
}
```

**引擎对比**：

| 特性 | ElevenLabs | Whisper 本地 |
|------|-----------|-------------|
| 延迟 | ~150ms | ~300ms |
| 准确率 | 高 | 中高 |
| 网络依赖 | 必需 | 无需 |
| 模型大小 | - | ~500MB (base) |
| CPU 占用 | 低 | 中 |

---

### 4.3 模块 C：SuperInjector SDK

**职责**：多策略文本注入，解决各类应用兼容性问题

```mermaid
graph TD
    Input[接收 Final 文本] --> Check{检查活跃窗口}
    
    Check -->|黑名单| Skip[跳过注入]
    Check -->|正常| L1{L1: UI 自动化}
    
    L1 -->|成功| Done[完成]
    L1 -->|失败| L2{L2: 智能剪贴板}
    
    L2 -->|成功| Done
    L2 -->|失败| L3{L3: 按键序列}
    
    L3 -->|成功| Done
    L3 -->|失败| Error[报告失败]

    style L1 fill:#51cf66
    style L2 fill:#feca57
    style L3 fill:#ff6b6b
```

**三级注入策略**：

| 级别 | 策略 | 实现 | 适用场景 |
|------|------|------|----------|
| L1 | UI 自动化 | accesskit + 平台 API | 现代应用 |
| L2 | 智能剪贴板 | 保存→写入→粘贴→恢复 | 大多数应用 |
| L3 | 按键序列 | enigo key_sequence | 保底方案 |

**关键接口定义**：

```rust
// src-tauri/src/super_injector/mod.rs

/// 注入策略
#[derive(Debug, Clone, Copy)]
pub enum InjectionStrategy {
    Auto,       // 自动选择最佳策略
    L1Only,     // 仅 UI 自动化
    L2Only,     // 仅剪贴板
    L3Only,     // 仅按键
}

/// 注入结果
pub struct InjectionResult {
    pub success: bool,
    pub strategy_used: InjectionStrategy,
    pub chars_injected: usize,
    pub duration_ms: u64,
}

/// 超级注入器
pub struct SuperInjector {
    window_tracker: WindowTracker,
    blacklist: Vec<String>,
    default_strategy: InjectionStrategy,
}

impl SuperInjector {
    pub fn new(config: InjectorConfig) -> Self;
    
    /// 执行注入（自动重试降级）
    pub async fn inject(&self, text: &str) -> Result<InjectionResult>;
    
    /// 检查 Accessibility 权限
    pub fn check_permissions() -> PermissionStatus;
    
    /// 请求权限
    pub fn request_permissions() -> Result<()>;
}
```

---

## 5. 详细实施计划

### 5.1 阶段一：SDK 接口定义与基础框架（Week 1-2）

```mermaid
gantt
    title 阶段一：SDK 接口定义
    dateFormat YYYY-MM-DD
    section 基础设施
    初始化 Tauri v2 项目          :a1, 2025-01-06, 2d
    配置 Cargo.toml 依赖          :a2, after a1, 1d
    section SDK 接口
    定义 AudioCore 接口           :b1, after a2, 2d
    定义 ASRProvider Trait        :b2, after b1, 2d
    定义 SuperInjector 接口       :b3, after b2, 2d
    section 通信框架
    实现 Channel 状态管理         :c1, after b3, 3d
    前端 Zustand Store 设计       :c2, after c1, 2d
```

**任务清单**：

- [ ] **P1-1** 初始化 Tauri v2 项目
  - 创建项目骨架
  - 配置 Cargo.toml 添加新依赖：`ort`（ONNX）, `whisper-rs`, `accesskit`
  - 验证编译通过

- [ ] **P1-2** 定义 SDK 核心 Trait
  - `AudioCore` 模块接口
  - `TranscriptionProvider` 特征
  - `InjectionStrategy` 枚举与 `SuperInjector` 接口

- [ ] **P1-3** 实现 AppState Channel 模式
  - 沿用 v2.0 `watch`/`mpsc`/`oneshot` 通道设计
  - 新增 `AudioEvent` 和 `TranscriptionEvent` 通道

**产出物**：

- `src-tauri/src/audio_core/mod.rs` - 接口定义
- `src-tauri/src/asr_provider/mod.rs` - 接口定义
- `src-tauri/src/super_injector/mod.rs` - 接口定义

---

### 5.2 阶段二：音频处理管道构建（Week 3-4）

```mermaid
gantt
    title 阶段二：AudioCore SDK 实现
    dateFormat YYYY-MM-DD
    section 音频采集
    AudioCapture 设备枚举         :a1, 2025-01-20, 2d
    自适应重采样 (rubato)         :a2, after a1, 3d
    section 降噪处理
    nnnoiseless 集成优化          :b1, after a2, 2d
    section VAD
    Silero ONNX 模型集成          :c1, after b1, 3d
    VAD 状态机实现                :c2, after c1, 2d
    section 集成
    RingBuffer 优化               :d1, after c2, 2d
    音量等级计算同步前端          :d2, after d1, 1d
```

**任务清单**：

- [ ] **P2-1** AudioCapture 升级
  - 设备枚举与选择
  - 采样率自动检测
  - 立体声→单声道转换

- [ ] **P2-2** rubato 自适应重采样
  - 支持输入：16k/44.1k/48k/96k
  - 输出：统一 16kHz
  - 动态块大小适配

- [ ] **P2-3** Silero VAD 集成
  - 下载 `silero_vad.onnx` 模型（~2MB）
  - `ort` ONNX Runtime 集成
  - 语音/静音状态机
  - 静音超时触发

- [ ] **P2-4** AudioCore 集成测试
  - 单元测试：重采样正确性
  - 集成测试：完整管道延迟

**产出物**：

- `src-tauri/src/audio_core/capture.rs` - 音频采集
- `src-tauri/src/audio_core/resampler.rs` - 自适应重采样
- `src-tauri/src/audio_core/vad.rs` - Silero VAD
- `src-tauri/resources/silero_vad.onnx` - VAD 模型

---

### 5.3 阶段三：双转写引擎实现（Week 5-6）

```mermaid
gantt
    title 阶段三：ASRProvider SDK 实现
    dateFormat YYYY-MM-DD
    section ElevenLabs
    优化 WebSocket 客户端         :a1, 2025-02-03, 2d
    异常重连逻辑改进              :a2, after a1, 2d
    section Whisper
    whisper-rs 集成               :b1, after a2, 3d
    模型加载与缓存                :b2, after b1, 2d
    实时流式推理                  :b3, after b2, 3d
    section 引擎路由
    ASREngine 路由决策            :c1, after b3, 2d
    自动切换逻辑                  :c2, after c1, 2d
```

**任务清单**：

- [ ] **P3-1** ElevenLabs Provider 优化
  - 沿用 v2.0 WebSocket 实现
  - 改进重连指数退避策略
  - 网络状态检测

- [ ] **P3-2** Whisper Provider 实现
  - 集成 `whisper-rs` (whisper.cpp 绑定)
  - 支持 base/small/medium 模型选择
  - 模型自动下载与缓存
  - 流式推理（边听边转）

- [ ] **P3-3** ASREngine 路由器
  - 主备引擎切换逻辑
  - 网络断开检测→切换本地
  - 网络恢复→切回云端

**产出物**：

- `src-tauri/src/asr_provider/elevenlabs.rs` - 云端实现
- `src-tauri/src/asr_provider/whisper.rs` - 本地实现
- `src-tauri/src/asr_provider/engine.rs` - 引擎路由

---

### 5.4 阶段四：高可靠注入系统（Week 7-8）

```mermaid
gantt
    title 阶段四：SuperInjector SDK 实现
    dateFormat YYYY-MM-DD
    section 窗口追踪
    WindowTracker 增强            :a1, 2025-02-17, 2d
    黑名单规则引擎                :a2, after a1, 2d
    section L1 策略
    accesskit 集成研究            :b1, after a2, 2d
    macOS AXUIElement 封装        :b2, after b1, 3d
    section L2 策略
    剪贴板保护恢复                :c1, after b2, 2d
    section L3 策略
    enigo 按键优化                :d1, after c1, 1d
    section 权限
    Accessibility 自检            :e1, after d1, 2d
    引导 UI 设计                  :e2, after e1, 2d
```

**任务清单**：

- [ ] **P4-1** 窗口追踪增强
  - 使用 `active-win-pos-rs` 获取窗口信息
  - 黑名单配置化（TOML/JSON）
  - 应用类型检测

- [ ] **P4-2** L1 UI 自动化策略
  - macOS: AXUIElement 直接修改文本框值
  - Windows: UI Automation 接口
  - 失败检测与降级

- [ ] **P4-3** L2 智能剪贴板策略
  - 保存当前剪贴板内容
  - 写入转写文本
  - 模拟 Cmd/Ctrl+V
  - 休眠 150ms
  - 恢复原剪贴板

- [ ] **P4-4** Accessibility 权限引导
  - 权限状态自动检测
  - 首次启动引导弹窗
  - 系统偏好设置快捷跳转

**产出物**：

- `src-tauri/src/super_injector/window.rs` - 窗口追踪
- `src-tauri/src/super_injector/l1_automation.rs` - UI 自动化
- `src-tauri/src/super_injector/l2_clipboard.rs` - 剪贴板策略
- `src-tauri/src/super_injector/l3_keyboard.rs` - 按键策略
- `src-tauri/src/super_injector/permissions.rs` - 权限管理

---

## 6. 验证计划

### 6.1 单元测试

| 模块 | 测试项 | 验证方法 | 命令 |
|------|--------|----------|------|
| AudioCore | 重采样正确性 | 48k→16k 波形对比 | `cargo test audio_core` |
| AudioCore | VAD 准确率 | 标注数据集验证 | `cargo test vad_accuracy` |
| ASRProvider | Provider Trait 实现 | Mock 测试 | `cargo test asr_provider` |
| SuperInjector | 策略降级 | 模拟失败场景 | `cargo test injector` |

### 6.2 集成测试

| 场景 | 测试内容 | 验证方法 |
|------|----------|----------|
| 端到端延迟 | 音频→转写→注入 | 时间戳测量 < 500ms |
| 网络切换 | 云端断开→本地 | 模拟断网 |
| 多设备 | 不同麦克风采样率 | 设备轮换测试 |

### 6.3 手动测试清单

#### 测试 1：采样率自适应

1. 连接不同采样率的麦克风（如 44.1kHz USB 麦）
2. 启动 RAFlow
3. 录制一段语音
4. **验证**：转写正常完成，无采样率错误

#### 测试 2：VAD 自动结束

1. 启动录音
2. 说一句话后保持静音
3. **验证**：2 秒静音后自动结束录音并注入文本

#### 测试 3：本地 Whisper 转写

1. 断开网络
2. 启动录音
3. 说一段话
4. **验证**：本地 Whisper 完成转写（可能略慢）

#### 测试 4：终端注入

1. 打开 Terminal.app
2. 激活热键录音
3. 说 "hello world"
4. **验证**：文本成功注入到终端命令行

#### 测试 5：Accessibility 权限引导

1. 清除 RAFlow 的 Accessibility 权限
2. 首次启动应用
3. **验证**：弹出权限引导窗口，点击后跳转系统偏好设置

---

## 7. 风险评估与缓解策略

| 风险 | 概率 | 影响 | 缓解策略 |
|------|------|------|----------|
| Whisper 模型过大 | 中 | 下载慢/占用磁盘 | 提供 tiny/base 模型选项 |
| Silero VAD 准确率不足 | 低 | 误触发/漏检 | 结合能量检测双重验证 |
| L1 UI 自动化兼容性 | 高 | 部分应用失效 | 三级降级策略保底 |
| accesskit 学习成本 | 中 | 开发延期 | 优先 L2/L3，L1 后置 |
| ONNX Runtime 编译问题 | 低 | 阻塞开发 | 使用预编译静态库 |

---

## 8. 里程碑与时间表

```mermaid
gantt
    title RAFlow v3.0 开发时间表
    dateFormat YYYY-MM-DD
    
    section 阶段一
    SDK 接口定义          :milestone, m1, 2025-01-17, 0d
    
    section 阶段二
    AudioCore 完成        :milestone, m2, 2025-01-31, 0d
    
    section 阶段三
    ASRProvider 完成      :milestone, m3, 2025-02-14, 0d
    
    section 阶段四
    SuperInjector 完成    :milestone, m4, 2025-02-28, 0d
    
    section 发布
    Alpha 测试            :2025-03-01, 7d
    Beta 发布             :milestone, m5, 2025-03-07, 0d
    正式发布              :milestone, m6, 2025-03-21, 0d
```

| 里程碑 | 日期 | 交付物 |
|--------|------|--------|
| M1 SDK 接口定义 | 2025-01-17 | 接口文档 + 空实现 |
| M2 AudioCore | 2025-01-31 | 音频 SDK 可用 |
| M3 ASRProvider | 2025-02-14 | 双引擎可用 |
| M4 SuperInjector | 2025-02-28 | 全策略注入可用 |
| M5 Beta 发布 | 2025-03-07 | 功能完整版 |
| M6 正式发布 | 2025-03-21 | v3.0.0 |

---

## 附录

### A. 新增依赖清单

```toml
# Cargo.toml 新增依赖

# ONNX Runtime (Silero VAD)
ort = { version = "2.0", features = ["download-binaries"] }

# Whisper 本地模型
whisper-rs = "0.11"

# UI 自动化（可选，阶段四后置）
# accesskit = "0.12"
```

### B. 资源文件清单

| 文件 | 大小 | 用途 |
|------|------|------|
| `silero_vad.onnx` | ~2MB | VAD 模型 |
| `whisper-base.bin` | ~140MB | Whisper base 模型 |
| `whisper-tiny.bin` | ~75MB | Whisper tiny 模型（可选） |

### C. 与 v2.0 兼容性

- ✅ **配置文件**：v2.0 配置将自动迁移
- ✅ **热键**：默认热键不变
- ✅ **API Key**：ElevenLabs API Key 继续使用
- ⚠️ **模型下载**：首次使用本地 Whisper 需下载模型

---

**文档版本**: v3.0.0-plan
**创建日期**: 2025-12-21
**维护者**: RAFlow 开发团队
