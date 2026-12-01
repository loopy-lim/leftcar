import { useState } from 'react';
import { SITE_CONTENT } from '../content/site';
import './Hero.css';

function DisplayExample() {
  const [showNotes, setShowNotes] = useState(true);
  return (
    <figure className="display-example">
      <figcaption>태블릿 미리보기</figcaption>
      <div className="tablet-frame" id="tablet-example">
        <div className="tablet-screen">
          <div className="example-window slide-window">
            <div className="window-title">모니터 1 · 발표 자료</div>
            <div className="slide-page">
              <strong>이번 주 일정</strong>
              <svg className="slide-schedule" viewBox="0 0 200 60" preserveAspectRatio="none" aria-hidden="true"><path d="M0 1h200M0 20h200M0 39h200M0 58h200"/><rect x="2" y="5" width="80" height="11" rx="3"/><rect x="54" y="24" width="92" height="11" rx="3"/><rect x="129" y="43" width="68" height="11" rx="3"/></svg>
              <div className="slide-footer"><span>주간 회의</span><span>01 / 05</span></div>
            </div>
          </div>
          {showNotes && <div className="example-window notes-window">
            <div className="window-title">모니터 2 · 발표 메모</div>
            <div className="notes-page">
              <strong>진행 순서</strong>
              <ol><li>지난주 리뷰</li><li>일정 공유</li><li>질문 받기</li></ol>
            </div>
          </div>}
        </div>
      </div>
      <label className="example-switch">
        <input type="checkbox" checked={showNotes} aria-controls="tablet-example" onChange={event => setShowNotes(event.target.checked)} />
        두 번째 모니터도 보기
      </label>
    </figure>
  );
}

export function Hero() {
  const { hero } = SITE_CONTENT;
  return (
    <header className="hero" id="hero">
      <div className="masthead"><p className="hero-meta"><img src="/favicon.svg" width="28" height="28" alt="" />Leftcar</p><span>Mac · Windows → Android</span></div>
      <div className="hero-copy">
        <h1 className="hero-headline">{hero.headline[0]} <span>{hero.headline[1]}</span></h1>
        <p className="hero-subcopy">{hero.subcopy}</p>
        <div className="hero-ctas">
          <a href={hero.cta1.url} className="cta primary-cta">{hero.cta1.label}<span aria-hidden="true">↓</span></a>
          <a href={hero.cta2.url} className="cta secondary-cta">{hero.cta2.label}</a>
        </div>
      </div>
      <DisplayExample />
    </header>
  );
}
