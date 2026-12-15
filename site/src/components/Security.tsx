import { SITE_CONTENT } from '../content/site';

export function Security() {
  const { title, items, privacy } = SITE_CONTENT.security;
  return (
    <section className="section-container security" id="security" aria-labelledby="security-title">
      <div>
        <h2 id="security-title">{title}</h2>
        <a className="text-link" href={privacy}>보안과 권한 자세히 보기 <span aria-hidden="true">↗</span></a>
      </div>
      <div className="permissions">
        {items.map(item => (
          <div key={item.title}>
            <h3>{item.title}</h3>
            <p>{item.description}</p>
          </div>
        ))}
      </div>
    </section>
  );
}
