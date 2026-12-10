import { SITE_CONTENT } from '../content/site';
import { LivePreview } from './LivePreview';
import './Hero.css';

export function Hero() {
  const { brand, nav, hero } = SITE_CONTENT;

  return (
    <header className="hero-shell" id="hero">
      <a className="skip-link" href="#main">
        본문으로 건너뛰기
      </a>

      <div className="masthead">
        <a className="brand-mark" href="#hero">
          <img src="/favicon.svg" width="28" height="28" alt="" />
          <span>{brand.name}</span>
        </a>
        <nav className="masthead-nav" aria-label="주요 메뉴">
          <ul>
            {nav.map((item) => (
              <li key={item.id}>
                <a href={item.href}>{item.label}</a>
              </li>
            ))}
          </ul>
        </nav>
      </div>

      <div className="hero-grid">
        <div className="hero-copy">
          <p className="hero-eyebrow">{hero.eyebrow}</p>
          <h1 className="hero-headline">
            {hero.headline[0]} <span>{hero.headline[1]}</span>
          </h1>
          <p className="hero-subcopy">{hero.subcopy}</p>
          <div className="hero-ctas">
            <a href={hero.ctaPrimary.url} className="cta primary-cta">
              {hero.ctaPrimary.label}
              <span aria-hidden="true">↓</span>
            </a>
            <a href={hero.ctaSecondary.url} className="cta secondary-cta">
              {hero.ctaSecondary.label}
            </a>
          </div>
          <p className="hero-fact">{hero.releaseFact}</p>
        </div>

        <LivePreview />
      </div>
    </header>
  );
}
