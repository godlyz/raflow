# RAFlow v3.0 系统全量重构与深度设计文档

## 1. 系统定义 (System Definition)

RAFlow 是一款基于 Tauri v2 的桌面级实时语音听写工具，核心逻辑为：**热键唤醒 -> 语音采集处理 -> 多引擎转写 (ASR) -> 智能文本注入**。

### 1.1 核心价值

- **零摩擦输入**：全局热键唤醒，实现说话即上屏。
- **混合动力**：支持 ElevenLabs 云端转写与本地 Whisper 离线转写无缝切换。
- **极端稳定**：解决 v2.0 在特殊应用（如终端、密码框）中注入失败的问题。

------

## 2. 技术栈约束 (Tech Stack)

- **核心框架**: Tauri 2.1.0+ (Rust 2024 Edition)。
- **前端**: React 19, TypeScript 5.8, Zustand 5.0 (状态管理), Tailwind CSS 4。
- **音频处理**: `cpal` (采集), `nnnoiseless` (降噪), `rubato` (重采样), `Silero VAD` (ONNX 推理)。
- **转写/推理**: `whisper-rs` (本地 ASR), `tokio-tungstenite` (云端 WebSocket)。
- **系统交互**: `enigo` (模拟输入), `active-win-pos-rs` (窗口追踪), `accesskit` (UI 自动化注入)。

------

## 3. SDK 模块化详细设计 (Modular Design)

### 3.1 模块 A：音频采集与处理 SDK (`AudioCore`)

**改进点**：解决 v2.0 强制 48kHz 的限制，增加精准人声检测。

- **A-1 采样率自适应**：使用 `rubato` 库，自动将系统麦克风采样率（如 44.1k/96k）转换为各引擎所需的 16kHz。
- **A-2 实时降噪**：集成 `nnnoiseless` 过滤背景噪音。
- **A-3 VAD 检测**：集成 `Silero VAD` (通过 `ort` 加载 ONNX 模型)。仅在有人声说话时向转写引擎发送数据，减少带宽消耗和无效转写。
- **A-4 无锁缓冲**：使用 `RingBuffer` (crossbeam-queue) 隔离音频采集线程与数据处理任务。

### 3.2 模块 B：转写引擎 SDK (`ASRProvider`)

**重构点**：定义统一 `TranscriptionProvider` 特征，支持多后端。

- **B-1 Provider Trait**:
	- `start()`: 初始化连接或加载模型。
	- `push_audio(pcm_data)`: 推送 PCM 语音数据。
	- `on_event(callback)`: 向上层分发 `Partial` (实时) 和 `Final` (确认) 文本。
- **B-2 云端实现 (ElevenLabs)**: 基于 WebSocket 传输音频切片，处理 `committed_transcript` 协议消息。
- **B-3 本地实现 (Whisper)**: 加载本地 `.bin` 模型文件，通过 `whisper-rs` 执行实时 ASR。

### 3.3 模块 C：文本注入 SDK (`SuperInjector`)

**改进点**：解决 v2.0 中 Accessibility 权限和 Terminal 注入失效问题。

- **L1 (UI Automation)**: 尝试利用 `accesskit` 或平台原生 API 直接获取焦点文本框的 `Value` 属性并修改。
- **L2 (Smart Paste)**: 保存原剪贴板 -> 写入新内容 -> 模拟 `Cmd/Ctrl+V` -> 等待 150ms -> 恢复原剪贴板内容。
- **L3 (Keystroke)**: 作为保底，使用 `enigo` 以按键序列形式输入文本。
- **注入保护**：注入前检测活跃窗口，禁止注入到黑名单应用（如 1Password）。

------

## 4. 关键流程设计 (Execution Flow)

### 4.1 全局 Orchestrator (调度器) 逻辑

1. **唤醒**：监听到全局热键（默认 `Cmd+Shift+\`）。
2. **状态初始化**：`AppController` 唤起悬浮窗 UI，启动 `AudioCore` 管道。
3. **转写路由**：根据网络状态自动决定数据流向 ElevenLabs 或本地 Whisper。
4. **UI 反馈**：前端通过 Tauri Event 接收 `partial_transcript` 并实时渲染。
5. **结束判定**：用户松开热键或 `Silero VAD` 检测到连续静音 2 秒。
6. **智能注入**：隐藏 UI -> **休眠 300ms** (确保焦点归还目标应用) -> 执行 L1-L3 注入策略。

------

## 5. 前端架构与状态管理

- **Zustand Stores**:
	- `useTranscriptStore`: 管理实时文本、录音状态、音量条能量值。
	- `useSettingsStore`: 管理 API Key、模型选择、注入策略级别。
- **UI 组件**:
	- `Overlay`: 置顶透明窗口，显示波形和转写文字。
	- `Settings`: 设置面板，用于配置热键和引擎参数。

------

## 6. 开发任务分解 (Task Breakdown)

### 第一阶段：SDK 接口定义与基础框架

- [ ] 初始化 Tauri v2 项目，配置 `Cargo.toml` 依赖。
- [ ] 定义 `TranscriptionProvider` 和 `InjectionStrategy` 的 Rust Traits。
- [ ] 实现全局 `AppState` 的 Channel 通信模式。

### 第二阶段：音频处理管道构建

- [ ] 实现 `AudioCapture`：支持设备枚举与自动重采样。
- [ ] 集成 `nnnoiseless` 和 `Silero VAD`。
- [ ] 实现 RMS 能量计算并同步至前端。

### 第三阶段：双转写引擎实现

- [ ] **ElevenLabs**: 实现 WebSocket 客户端逻辑及异常重连。
- [ ] **Whisper**: 集成 `whisper-rs` 并测试本地模型加载性能。

### 第四阶段：高可靠注入系统

- [ ] 实现窗口追踪逻辑，维护黑名单过滤。
- [ ] 实现 L2 剪贴板恢复注入模式。
- [ ] 增加 macOS Accessibility 权限自检引导逻辑。

------

## 7. 性能与安全约束

- **CPU**: 运行时的平均 CPU 占用需小于 5% (基于 M1 芯片)。
- **内存**: 常驻内存不高于 60MB (不计本地模型占用)。
- **隐私**: 敏感应用 (由 WindowTracker 识别) 必须自动阻断录音。

