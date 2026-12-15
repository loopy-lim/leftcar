import { useState } from 'react';
import './LivePreview.css';

const monitors = ['발표 자료', '발표 메모'];

function Presentation() {
  return (
    <div className="slide-page">
      <small>FIELD NOTES &nbsp; / &nbsp; 01</small>
      <strong>산의 기록</strong>
    </div>
  );
}

function Notes() {
  return (
    <div className="notes-page">
      <strong>발표 순서</strong>
      <ul><li>촬영 장소 소개</li><li>시간대별 풍경</li><li>질문과 답변</li></ul>
    </div>
  );
}

export function LivePreview() {
  const [selected, setSelected] = useState(monitors);
  const [session, setSession] = useState<'view' | 'control' | 'stopped'>('view');
  const stopped = session === 'stopped';
  const controlling = session === 'control';
  const empty = selected.length === 0;

  function toggleMonitor(name: string) {
    if (selected.includes(name)) {
      if (selected.length === 1) setSession('view');
      setSelected(selected.filter(item => item !== name));
    } else {
      setSelected([...selected, name]);
    }
  }

  return (
    <figure className="live-preview" aria-label="화면 공유 미리보기">
      <figcaption>
        <span><img src="/favicon.svg" width="24" height="24" alt="" />Leftcar Host</span>
        미리보기
      </figcaption>
      <div className="session-info">
        <strong>Galaxy Tab</strong>
        <span role="status">{stopped ? '공유 중단됨' : empty ? '모니터 선택 대기' : `${selected.length}개 공유 중 · ${controlling ? '원격 입력 허용' : '보기 전용'}`}</span>
      </div>
      <div className="tablet-screen" id="screens">
        {stopped || empty ? (
          <p>{stopped ? '공유를 중단했습니다. 아래에서 다시 시작할 수 있어요.' : '아래에서 공유할 모니터를 선택하세요.'}</p>
        ) : monitors.map((name, index) => selected.includes(name) && (
          <div key={name} className="pane">
            <div className="titlebar">모니터 {index + 1} · {name}</div>
            {index === 0 ? <Presentation /> : <Notes />}
          </div>
        ))}
      </div>
      <div className="dock">
        <div role="group" aria-label="공유할 모니터 선택">
          {monitors.map((name, index) => (
            <button type="button" key={name} disabled={stopped} aria-pressed={selected.includes(name)} aria-controls="screens" onClick={() => toggleMonitor(name)}>
              <svg viewBox="0 0 24 24" aria-hidden="true"><rect x="2" y="4" width="20" height="14" rx="2" /><path d="M9 21h6" /></svg>
              모니터 {index + 1}
            </button>
          ))}
        </div>
        <div>
          <button type="button" disabled={empty || stopped} onClick={() => setSession(controlling ? 'view' : 'control')}>
            {controlling ? '입력 차단' : '입력 허용'}
          </button>
          <button type="button" className="session-action" disabled={empty} onClick={() => setSession(stopped ? 'view' : 'stopped')}>
            {stopped ? '다시 공유' : '공유 중단'}
          </button>
        </div>
      </div>
    </figure>
  );
}
