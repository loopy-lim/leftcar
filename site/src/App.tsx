import { Hero } from './components/Hero';
import { FirstSteps } from './components/FirstSteps';
import { Security } from './components/Security';
import { Status } from './components/Status';
import { Footer } from './components/Footer';
import { SITE_CONTENT } from './content/site';

function App() {
  return (
    <>
      <a className="skip-link" href="#main">본문으로 건너뛰기</a>
      <header className="masthead" id="top">
        <div className="container">
          <a className="brand-mark" href="#top">
            <img src="/favicon.svg" width="32" height="32" alt="" />Leftcar
          </a>
          <nav aria-label="주요 메뉴">
            {SITE_CONTENT.nav.map(({ href, label }) => (
              <a key={href} href={href}>{label}</a>
            ))}
          </nav>
        </div>
      </header>
      <main className="container" id="main" tabIndex={-1}>
        <Hero />
        <section className="section-container" id="features" aria-labelledby="features-title">
          <h2 id="features-title">주요 기능</h2>
          <div className="features-grid">
            {SITE_CONTENT.features.map(({ title, description }) => (
              <div key={title}><h3>{title}</h3><p>{description}</p></div>
            ))}
          </div>
        </section>
        <FirstSteps />
        <Security />
        <Status />
      </main>
      <Footer />
    </>
  );
}

export default App;
