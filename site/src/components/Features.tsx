import { SITE_CONTENT } from '../content/site';
import './Features.css';

export function Features() {
  const { features } = SITE_CONTENT;

  return (
    <section
      className="section-container features-section"
      id="features"
      aria-labelledby="features-title"
    >
      <div className="section-heading">
        <h2 id="features-title" className="section-title">
          {features.title}
        </h2>
        <p className="section-lead">{features.lead}</p>
      </div>

      <div className="features-grid">
        {features.items.map((item) => (
          <article key={item.id} className="feature-card">
            <h3>{item.title}</h3>
            <p>{item.description}</p>
          </article>
        ))}
      </div>
    </section>
  );
}
