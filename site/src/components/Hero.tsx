import { SITE_CONTENT } from '../content/site';
import { LivePreview } from './LivePreview';
import './Hero.css';

export function Hero() {
  return (
    <section className="hero" id="hero" aria-labelledby="headline">
      <div className="hero-copy">
        <p className="eyebrow">Leftcar for Android</p>
        <h1 id="headline">컴퓨터 화면을 <span>내 태블릿에.</span></h1>
        <p className="hero-subcopy">발표 자료는 한쪽에, 메모는 다른 쪽에. 같은 네트워크에서 컴퓨터 모니터마다 Android 창을 따로 열어 보세요.</p>
        <div className="actions">
          <a href={SITE_CONTENT.releases} className="cta">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4" /></svg>
            설치 파일 받기
          </a>
          <a href="#start">연결 방법 <span aria-hidden="true">↓</span></a>
        </div>
        <p className="hero-fact">계정 없이 직접 연결 · MIT 오픈 소스</p>
      </div>
      <LivePreview />
    </section>
  );
}
