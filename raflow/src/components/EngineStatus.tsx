import React from 'react';
import './EngineStatus.css';

export type EngineType = 'elevenlabs' | 'whisper' | 'none';
export type EngineState = 'idle' | 'connecting' | 'connected' | 'transcribing' | 'error';

interface EngineStatusProps {
  currentEngine: EngineType;
  engineState: EngineState;
  isOnline: boolean;
  onEngineSwitch?: () => void;
}

export const EngineStatus: React.FC<EngineStatusProps> = ({
  currentEngine,
  engineState,
  isOnline,
  onEngineSwitch,
}) => {
  const getEngineLabel = () => {
    switch (currentEngine) {
      case 'elevenlabs':
        return '☁️ 云端';
      case 'whisper':
        return '💻 本地';
      default:
        return '❌ 未连接';
    }
  };

  const getStateLabel = () => {
    switch (engineState) {
      case 'idle':
        return '待机';
      case 'connecting':
        return '连接中...';
      case 'connected':
        return '已连接';
      case 'transcribing':
        return '转写中';
      case 'error':
        return '错误';
      default:
        return '';
    }
  };

  const getStateColor = () => {
    switch (engineState) {
      case 'connected':
      case 'transcribing':
        return '#48bb78';
      case 'connecting':
        return '#ecc94b';
      case 'error':
        return '#f56565';
      default:
        return '#718096';
    }
  };

  // 获取切换按钮文本（显示将切换到的引擎）
  const getSwitchLabel = () => {
    switch (currentEngine) {
      case 'elevenlabs':
        return '→ 本地';
      case 'whisper':
        return '→ 云端';
      default:
        return '切换';
    }
  };

  return (
    <div className="engine-status-container">
      <div className="engine-info">
        <div className="engine-type">
          <span className="engine-label">{getEngineLabel()}</span>
          {currentEngine === 'elevenlabs' && (
            <span className={`network-indicator ${isOnline ? 'online' : 'offline'}`}>
              {isOnline ? '🌐' : '📵'}
            </span>
          )}
        </div>
        <div className="engine-state" style={{ color: getStateColor() }}>
          <span className="state-dot" style={{ backgroundColor: getStateColor() }} />
          {getStateLabel()}
        </div>
      </div>
      
      {onEngineSwitch && (
        <button className="engine-switch-btn" onClick={onEngineSwitch}>
          {getSwitchLabel()}
        </button>
      )}
    </div>
  );
};

export default EngineStatus;
