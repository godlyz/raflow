import React, { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import './PermissionGuide.css';

interface PermissionGuideProps {
  onComplete: () => void;
}

type PermissionStatus = 'Granted' | 'Denied' | 'Unknown';

interface PermissionCheck {
  accessibility: PermissionStatus;
}

export const PermissionGuide: React.FC<PermissionGuideProps> = ({ onComplete }) => {
  const [status, setStatus] = useState<PermissionStatus>('Unknown');
  const [checking, setChecking] = useState(true);

  useEffect(() => {
    checkPermissions();
  }, []);

  const checkPermissions = async () => {
    setChecking(true);
    try {
      const result = await invoke<PermissionCheck>('check_permissions');
      setStatus(result.accessibility);
      if (result.accessibility === 'Granted') {
        // 已授权，自动完成
        setTimeout(onComplete, 500);
      }
    } catch (error) {
      console.error('Check permissions failed:', error);
      setStatus('Unknown');
    }
    setChecking(false);
  };

  const openSettings = async () => {
    try {
      await invoke('open_accessibility_settings');
    } catch (error) {
      console.error('Open settings failed:', error);
    }
  };

  const getStatusIcon = () => {
    switch (status) {
      case 'Granted':
        return '✅';
      case 'Denied':
        return '❌';
      default:
        return '❓';
    }
  };

  const getStatusText = () => {
    switch (status) {
      case 'Granted':
        return '已授权';
      case 'Denied':
        return '未授权';
      default:
        return '检查中...';
    }
  };

  if (status === 'Granted') {
    return (
      <div className="permission-guide-container success">
        <div className="permission-icon">✅</div>
        <h2>权限已就绪</h2>
        <p>RAFlow 可以正常工作了！</p>
      </div>
    );
  }

  return (
    <div className="permission-guide-container">
      <div className="permission-header">
        <div className="permission-icon">🔐</div>
        <h2>需要辅助功能权限</h2>
      </div>

      <p className="permission-description">
        RAFlow 需要辅助功能权限来将转写文本注入到其他应用程序中。
      </p>

      <div className="permission-status">
        <span className="status-icon">{getStatusIcon()}</span>
        <span className="status-text">{getStatusText()}</span>
      </div>

      <div className="permission-steps">
        <h3>授权步骤：</h3>
        <ol>
          <li>点击下方「打开设置」按钮</li>
          <li>在系统偏好设置中找到 RAFlow</li>
          <li>勾选 RAFlow 旁边的复选框</li>
          <li>返回此页面，点击「重新检查」</li>
        </ol>
      </div>

      <div className="permission-actions">
        <button className="btn-primary" onClick={openSettings}>
          打开设置
        </button>
        <button 
          className="btn-secondary" 
          onClick={checkPermissions}
          disabled={checking}
        >
          {checking ? '检查中...' : '重新检查'}
        </button>
        <button className="btn-text" onClick={onComplete}>
          稍后设置
        </button>
      </div>
    </div>
  );
};

export default PermissionGuide;
