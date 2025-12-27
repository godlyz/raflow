/**
 * 转写状态 Store
 * 管理实时转写文本、录音状态、音量等级
 */
import { create } from "zustand";

/** 引擎类型 */
export type EngineType = "elevenlabs" | "whisper";

/** 录音状态 */
export type RecordingState = "idle" | "recording" | "processing";

/** 转写状态接口 */
interface TranscriptState {
  // 数据
  partial: string;
  committed: string[];

  // UI 状态
  recordingState: RecordingState;
  audioLevel: number;
  currentEngine: EngineType;

  // VAD 状态
  isVoiceActive: boolean;

  // Actions
  setPartial: (text: string) => void;
  addCommitted: (text: string) => void;
  clearPartial: () => void;
  setRecordingState: (state: RecordingState) => void;
  setAudioLevel: (level: number) => void;
  setCurrentEngine: (engine: EngineType) => void;
  setVoiceActive: (active: boolean) => void;
  clear: () => void;
}

export const useTranscriptStore = create<TranscriptState>((set) => ({
  // 初始状态
  partial: "",
  committed: [],
  recordingState: "idle",
  audioLevel: 0,
  currentEngine: "elevenlabs",
  isVoiceActive: false,

  // Actions
  setPartial: (text) => set({ partial: text }),

  addCommitted: (text) =>
    set((state) => ({
      committed: [...state.committed, text],
      partial: "",
    })),

  clearPartial: () => set({ partial: "" }),

  setRecordingState: (recordingState) => set({ recordingState }),

  setAudioLevel: (audioLevel) => set({ audioLevel }),

  setCurrentEngine: (currentEngine) => set({ currentEngine }),

  setVoiceActive: (isVoiceActive) => set({ isVoiceActive }),

  clear: () =>
    set({
      partial: "",
      committed: [],
      recordingState: "idle",
      audioLevel: 0,
      isVoiceActive: false,
    }),
}));
