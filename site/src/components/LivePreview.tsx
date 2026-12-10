import { useState } from 'react';
import { SITE_CONTENT, type DemoMonitor } from '../content/site';
import './LivePreview.css';

function MonitorMiniature() {
  return (
    <svg className="monitor-mini" viewBox="0 0 20 14" aria-hidden="true">
      <rect x="1" y="1" width="18" height="10" rx="1.5" />
      <path d="M7 13h6" />
    </svg>
  );
}

function EditorScreen() {
  return (
    <div className="pane-body pane-editor">
      <div className="editor-tabs" aria-hidden="true">
        <span className="editor-tab-active">media_sender.rs</span>
        <span>control.rs</span>
      </div>
      <div className="editor-code" aria-hidden="true">
        <p><span className="ln">14</span><span className="kw">pub fn</span> <span className="fn">send_frame</span>(frame: &amp;Frame) &#123;</p>
        <p><span className="ln">15</span>  <span className="kw">let</span> nal = encoder.<span className="fn">encode_h264</span>(frame);</p>
        <p><span className="ln">16</span>  <span className="kw">let</span> pkt = cipher.<span className="fn">seal_aead</span>(&amp;nal);</p>
        <p><span className="ln">17</span>  socket.<span className="fn">send_to</span>(&amp;pkt, peer);</p>
        <p><span className="ln">18</span>&#125;</p>
      </div>
    </div>
  );
}

function LogsScreen() {
  return (
    <div className="pane-body pane-logs" aria-hidden="true">
      <div className="log-row"><span className="log-tag">HOST</span><span>LAN 192.168.0.14 · 암호화됨</span></div>
      <div className="log-row"><span className="log-tag">ENC</span><span>H.264 60fps · 하드웨어 경로</span></div>
      <div className="log-row"><span className="log-tag">NET</span><span>UDP 왕복 확인 · drop 0</span></div>
      <div className="log-row log-dim"><span className="log-tag">WIN</span><span>독립 Activity 창 유지 중</span></div>
    </div>
  );
}

function NotesScreen() {
  return (
    <div className="pane-body pane-notes">
      <strong>진행 순서</strong>
      <ol>
        <li>모니터마다 새 창 열기</li>
        <li>원격 입력 허용 확인</li>
        <li>Host에서 즉시 공유 중단</li>
      </ol>
    </div>
  );
}

function MonitorPane({ monitor }: { monitor: DemoMonitor }) {
  return (
    <div className={`stream-window stream-window-${monitor.id}`}>
      <div className="stream-titlebar">
        <span className="stream-title">{monitor.windowTitle}</span>
        <span className="stream-res tabular">{monitor.resolution}</span>
      </div>
      {monitor.id === 'editor' && <EditorScreen />}
      {monitor.id === 'logs' && <LogsScreen />}
      {monitor.id === 'notes' && <NotesScreen />}
    </div>
  );
}

export function LivePreview() {
  const { demo } = SITE_CONTENT;
  const [selectedIds, setSelectedIds] = useState<DemoMonitor['id'][]>(['editor', 'logs']);
  const [sharing, setSharing] = useState(true);
  const [inputAllowed, setInputAllowed] = useState(false);

  const activeMonitors = demo.monitors.filter((monitor) => selectedIds.includes(monitor.id));
  const totalMbps = activeMonitors.reduce((sum, monitor) => sum + monitor.mbps, 0);
  const isStreaming = sharing && activeMonitors.length > 0;

  function toggleMonitor(id: DemoMonitor['id']) {
    setSharing(true);
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
  }

  function handleToggleSharing() {
    if (sharing) {
      setSharing(false);
      return;
    }
    if (selectedIds.length === 0) {
      setSelectedIds(['editor', 'logs']);
    }
    setSharing(true);
  }

  return (
    <figure className="live-preview" aria-label={demo.caption}>
      <figcaption className="preview-caption">
        <span>태블릿 다중 창 미리보기</span>
        <span className="preview-caption-hint">아래 Host 버튼으로 창을 켜고 꺼 보세요</span>
      </figcaption>

      <div className="tablet-shell" id="tablet-example">
        <div
          className={`tablet-viewport windows-${isStreaming ? activeMonitors.length : 0}`}
        >
          {!sharing ? (
            <div className="stream-stopped">
              <p className="stopped-title">Host에서 화면 공유를 중단했습니다</p>
              <p className="stopped-desc">다시 보려면 컴퓨터(Host)에서 공유를 시작하세요.</p>
              <button
                type="button"
                className="recovery-btn"
                onClick={handleToggleSharing}
              >
                다시 공유 시작
              </button>
            </div>
          ) : activeMonitors.length === 0 ? (
            <div className="stream-stopped">
              <p className="stopped-title">열린 모니터 창이 없습니다</p>
              <p className="stopped-desc">아래에서 승인할 모니터를 고르면 독립 창으로 열립니다.</p>
            </div>
          ) : (
            activeMonitors.map((monitor) => (
              <MonitorPane key={monitor.id} monitor={monitor} />
            ))
          )}
        </div>
      </div>

      <div className="host-dock" aria-label="Leftcar Host 제어">
        <div className="host-dock-top">
          <div className="host-identity">
            <span className={`host-dot ${isStreaming ? 'is-live' : ''}`} aria-hidden="true" />
            <span className="host-name">{demo.hostLabel}</span>
            <span className="host-state">
              {isStreaming ? '공유 중' : sharing ? '모니터 선택 대기' : '공유 중단됨'}
            </span>
          </div>
          <div className="host-metrics tabular">
            {isStreaming ? (
              <>
                <span>60.0 FPS</span>
                <span aria-hidden="true">·</span>
                <span>{totalMbps.toFixed(1)} Mbps</span>
                {inputAllowed && (
                  <>
                    <span aria-hidden="true">·</span>
                    <span className="host-input-active">입력 허용</span>
                  </>
                )}
              </>
            ) : (
              <span>{demo.deviceLabel}</span>
            )}
          </div>
        </div>

        <div className="host-dock-controls">
          <div className="monitor-toggles" role="group" aria-label="공유할 모니터 선택">
            {demo.monitors.map((monitor) => {
              const active = sharing && selectedIds.includes(monitor.id);
              return (
                <button
                  key={monitor.id}
                  type="button"
                  className={`dock-btn ${active ? 'is-active' : ''}`}
                  aria-pressed={active}
                  aria-controls="tablet-example"
                  onClick={() => toggleMonitor(monitor.id)}
                >
                  <MonitorMiniature />
                  <span>{monitor.shortLabel}</span>
                </button>
              );
            })}
          </div>

          <div className="session-toggles">
            <button
              type="button"
              className={`dock-btn ${inputAllowed ? 'is-active' : ''}`}
              aria-pressed={inputAllowed}
              onClick={() => setInputAllowed((prev) => !prev)}
            >
              {inputAllowed ? '원격 입력 허용' : '원격 입력 잠금'}
            </button>
            <button
              type="button"
              className={`dock-btn dock-btn-stop ${!sharing ? 'is-resume' : ''}`}
              onClick={handleToggleSharing}
            >
              {sharing ? '공유 중단' : '다시 공유'}
            </button>
          </div>
        </div>
      </div>
    </figure>
  );
}
