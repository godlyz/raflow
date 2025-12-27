import React, { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useSettingsStore } from '../store';
import './SettingsPanel.css';

interface ModelInfo {
  name: string;
  display_name: string;
  size_mb: number;
  downloaded: boolean;
}

interface SettingsPanelProps {
  onClose: () => void;
}

export const SettingsPanel: React.FC<SettingsPanelProps> = ({ onClose }) => {
  const {
    elevenlabsApiKey,
    preferredEngine,
    language,
    setElevenlabsApiKey,
    setPreferredEngine,
    setLanguage,
  } = useSettingsStore();

  const [apiKey, setApiKey] = useState(elevenlabsApiKey);
  const [hotkey] = useState('⌘+Shift+\\');
  const [modelsPath, setModelsPath] = useState('');
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [downloading, setDownloading] = useState<string | null>(null);
  const [selectedModel, setSelectedModel] = useState('small');

  // 加载模型信息
  useEffect(() => {
    const loadModels = async () => {
      try {
        const path = await invoke<string>('get_models_path');
        setModelsPath(path);
        const modelList = await invoke<ModelInfo[]>('list_models');
        setModels(modelList);
      } catch (e) {
        console.error('Failed to load models:', e);
      }
    };
    loadModels();
  }, []);

  const handleDownload = async (modelName: string) => {
    setDownloading(modelName);
    try {
      await invoke('download_model', { modelName });
      // 刷新模型列表
      setTimeout(async () => {
        const modelList = await invoke<ModelInfo[]>('list_models');
        setModels(modelList);
        setDownloading(null);
      }, 2000);
    } catch (e) {
      console.error('Download failed:', e);
      setDownloading(null);
    }
  };

  const handleSave = () => {
    setElevenlabsApiKey(apiKey);
    onClose();
  };

  return (
    <div className="settings-overlay" onClick={onClose}>
      <div className="settings-panel" onClick={(e) => e.stopPropagation()}>
        <div className="settings-header">
          <h2>⚙️ 设置</h2>
          <button className="close-btn" onClick={onClose}>✕</button>
        </div>

        <div className="settings-content">
          {/* 快捷键设置 */}
          <div className="settings-section">
            <h3>🎹 快捷键</h3>
            <div className="form-group">
              <label>全局录音快捷键</label>
              <input
                type="text"
                value={hotkey}
                readOnly
                placeholder="按下快捷键..."
                style={{ fontFamily: 'monospace' }}
              />
              <small>当前快捷键：⌘+Shift+\（暂不可修改）</small>
            </div>
          </div>

          {/* 模型管理 */}
          <div className="settings-section">
            <h3>🧠 本地模型</h3>
            <div className="form-group">
              <label>当前使用</label>
              <select
                value={selectedModel}
                onChange={(e) => setSelectedModel(e.target.value)}
              >
                {models.filter(m => m.downloaded).map((model) => (
                  <option key={model.name} value={model.name}>
                    {model.display_name} ({model.size_mb}MB)
                  </option>
                ))}
              </select>
              <small>模型越大，准确度越高，速度越慢</small>
            </div>
            <div className="form-group">
              <label>存储位置</label>
              <input
                type="text"
                value={modelsPath}
                readOnly
                style={{ fontSize: '11px' }}
              />
            </div>
            <div className="model-list">
              {models.map((model) => (
                <div key={model.name} className="model-item">
                  <div className="model-info">
                    <span className="model-name">
                      {model.display_name}
                      {model.name === selectedModel && ' ✓'}
                    </span>
                    <span className="model-size">{model.size_mb}MB</span>
                  </div>
                  {model.downloaded ? (
                    model.name === selectedModel ? (
                      <span className="model-status downloaded">使用中</span>
                    ) : (
                      <button 
                        className="btn-download"
                        onClick={() => setSelectedModel(model.name)}
                      >
                        使用
                      </button>
                    )
                  ) : downloading === model.name ? (
                    <span className="model-status downloading">下载中...</span>
                  ) : (
                    <button 
                      className="btn-download"
                      onClick={() => handleDownload(model.name)}
                    >
                      下载
                    </button>
                  )}
                </div>
              ))}
            </div>
          </div>

          {/* API Key */}
          <div className="settings-section">
            <h3>☁️ ElevenLabs API</h3>
            <div className="form-group">
              <label>API Key</label>
              <input
                type="password"
                value={apiKey}
                onChange={(e) => setApiKey(e.target.value)}
                placeholder="输入 ElevenLabs API Key..."
              />
              <small>
                <a href="https://elevenlabs.io/app/settings/api-keys" target="_blank" rel="noreferrer">
                  获取 API Key →
                </a>
              </small>
            </div>
          </div>

          {/* 引擎选择 */}
          <div className="settings-section">
            <h3>🎯 转写引擎</h3>
            <div className="form-group">
              <label>首选引擎</label>
              <select
                value={preferredEngine}
                onChange={(e) => setPreferredEngine(e.target.value as 'elevenlabs' | 'whisper')}
              >
                <option value="whisper">💻 Whisper（本地）</option>
                <option value="elevenlabs">☁️ ElevenLabs（云端）</option>
              </select>
            </div>
          </div>

          {/* 语言 */}
          <div className="settings-section">
            <h3>🌐 语言</h3>
            <div className="form-group">
              <label>转写语言</label>
              <select
                value={language}
                onChange={(e) => setLanguage(e.target.value)}
              >
                <option value="zh">中文</option>
                <option value="en">English</option>
                <option value="ja">日本語</option>
                <option value="ko">한국어</option>
              </select>
            </div>
          </div>
        </div>

        <div className="settings-footer">
          <button className="btn-secondary" onClick={onClose}>取消</button>
          <button className="btn-primary" onClick={handleSave}>保存</button>
        </div>
      </div>
    </div>
  );
};

export default SettingsPanel;
