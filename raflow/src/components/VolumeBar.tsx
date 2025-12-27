import React from 'react';
import './VolumeBar.css';

interface VolumeBarProps {
  level: number; // 0-100
  isRecording: boolean;
}

export const VolumeBar: React.FC<VolumeBarProps> = ({ level, isRecording }) => {
  // 根据音量等级计算颜色
  const getBarColor = () => {
    if (!isRecording) return '#4a5568';
    if (level > 80) return '#f56565'; // 红色 - 过高
    if (level > 50) return '#48bb78'; // 绿色 - 正常
    return '#4299e1'; // 蓝色 - 低
  };

  // 生成波形柱
  const bars = Array.from({ length: 20 }, (_, i) => {
    const barLevel = (i + 1) * 5; // 每个柱代表 5%
    const isActive = level >= barLevel;
    return (
      <div
        key={i}
        className={`volume-bar-segment ${isActive ? 'active' : ''}`}
        style={{
          backgroundColor: isActive ? getBarColor() : undefined,
          animationDelay: `${i * 20}ms`,
        }}
      />
    );
  });

  return (
    <div className="volume-bar-container">
      <div className="volume-bar-label">
        <span className="volume-icon">🎤</span>
        <span className="volume-text">{isRecording ? `${Math.round(level)}%` : '待机'}</span>
      </div>
      <div className="volume-bar-track">
        {bars}
      </div>
    </div>
  );
};

export default VolumeBar;
