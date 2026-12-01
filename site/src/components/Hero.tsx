import { SITE_CONTENT } from '../content/site';
import './Hero.css';

export function Hero() {
  const { hero } = SITE_CONTENT;

  return (
    <header className="hero" id="hero">
      <div className="hero-copy">
        <p className="hero-meta">Leftcar</p>
        <h1 className="hero-headline">{hero.headline}</h1>
        <p className="hero-subcopy">{hero.subcopy}</p>
        <div className="hero-ctas">
          <a href={hero.cta1.url} className="cta primary-cta">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v12m-5-5 5 5 5-5M5 17v4h14v-4" /></svg>
            {hero.cta1.label}
          </a>
          <a href={hero.cta2.url} className="cta secondary-cta">{hero.cta2.label}</a>
        </div>
        <p className="hero-license">{hero.badge}</p>
      </div>
      <svg className="hero-diagram" viewBox="0 0 452 308" aria-hidden="true">
        <rect className="diagram-device" x="20" y="33" width="225" height="148" rx="10" />
        <rect className="diagram-screen" x="30" y="43" width="205" height="128" rx="4" />
        <path className="diagram-outline" d="M111 181v22m42-22v22m-58 1h75" />
        <rect className="diagram-window" x="55" y="65" width="127" height="79" rx="5" />
        <path className="diagram-detail" d="M55 81h127M67 73h1m7 0h1m7 0h1M69 124l20-22 14 14 20-25 39 34" />
        <path className="diagram-route" d="M256 103h62l-9-9m9 9-9 9" />
        <rect className="diagram-device" x="176" y="128" width="256" height="150" rx="13" />
        <rect className="diagram-screen" x="186" y="138" width="236" height="130" rx="6" />
        <rect className="diagram-window" x="205" y="156" width="130" height="80" rx="5" />
        <path className="diagram-detail" d="M205 171h130m-118-8h1m7 0h1m7 0h1m-13 56 20-22 14 14 20-25 42 34" />
        <rect className="diagram-window" x="348" y="164" width="53" height="87" rx="5" />
        <path className="diagram-detail" d="M348 180h53m-43-8h1m6 0h1m-5 24h27m-27 10h20m-20 10h27" />
      </svg>
    </header>
  );
}
