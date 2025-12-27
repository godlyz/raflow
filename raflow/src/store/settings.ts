/**
 * 设置状态 Store
 * 管理 API Key、模型选择、注入策略等配置
 */
import { create } from 'zustand';
import { persist } from 'zustand/middleware';

/** Whisper 模型大小 */
export type WhisperModelSize = 'tiny' | 'base' | 'small' | 'medium' | 'large';

/** 注入策略 */
export type InjectionStrategy = 'auto' | 'l1' | 'l2' | 'l3';

/** 设置状态接口 */
interface SettingsState {
  // API 配置
  elevenlabsApiKey: string;
  
  // 引擎配置
  preferredEngine: 'elevenlabs' | 'whisper';
  autoSwitch: boolean;
  whisperModelSize: WhisperModelSize;
  
  // 音频配置
  inputDevice: string | null;
  enableDenoise: boolean;
  enableVad: boolean;
  vadThreshold: number;
  silenceDurationMs: number;
  
  // 注入配置
  injectionStrategy: InjectionStrategy;
  preInjectDelayMs: number;
  
  // 热键
  hotkey: string;
  
  // 语言
  language: string;
  
  // Actions
  setElevenlabsApiKey: (key: string) => void;
  setPreferredEngine: (engine: 'elevenlabs' | 'whisper') => void;
  setAutoSwitch: (enabled: boolean) => void;
  setWhisperModelSize: (size: WhisperModelSize) => void;
  setInputDevice: (device: string | null) => void;
  setEnableDenoise: (enabled: boolean) => void;
  setEnableVad: (enabled: boolean) => void;
  setVadThreshold: (threshold: number) => void;
  setSilenceDurationMs: (duration: number) => void;
  setInjectionStrategy: (strategy: InjectionStrategy) => void;
  setPreInjectDelayMs: (delay: number) => void;
  setHotkey: (hotkey: string) => void;
  setLanguage: (language: string) => void;
}

export const useSettingsStore = create<SettingsState>()(
  persist(
    (set) => ({
      // 初始状态
      elevenlabsApiKey: '',
      preferredEngine: 'elevenlabs',
      autoSwitch: true,
      whisperModelSize: 'base',
      inputDevice: null,
      enableDenoise: true,
      enableVad: true,
      vadThreshold: 0.5,
      silenceDurationMs: 2000,
      injectionStrategy: 'auto',
      preInjectDelayMs: 300,
      hotkey: 'CmdOrCtrl+Shift+\\',
      language: 'zh',

      // Actions
      setElevenlabsApiKey: (elevenlabsApiKey) => set({ elevenlabsApiKey }),
      setPreferredEngine: (preferredEngine) => set({ preferredEngine }),
      setAutoSwitch: (autoSwitch) => set({ autoSwitch }),
      setWhisperModelSize: (whisperModelSize) => set({ whisperModelSize }),
      setInputDevice: (inputDevice) => set({ inputDevice }),
      setEnableDenoise: (enableDenoise) => set({ enableDenoise }),
      setEnableVad: (enableVad) => set({ enableVad }),
      setVadThreshold: (vadThreshold) => set({ vadThreshold }),
      setSilenceDurationMs: (silenceDurationMs) => set({ silenceDurationMs }),
      setInjectionStrategy: (injectionStrategy) => set({ injectionStrategy }),
      setPreInjectDelayMs: (preInjectDelayMs) => set({ preInjectDelayMs }),
      setHotkey: (hotkey) => set({ hotkey }),
      setLanguage: (language) => set({ language }),
    }),
    {
      name: 'raflow-settings',
    }
  )
);
