import { SITE_CONTENT } from '../content/site';
import './Status.css';

export function Status() {
  const { title, lead, items, signingNotice, releaseLink, supportLink } = SITE_CONTENT.status;
  return (
    <details id="status" className="install-files">
      <summary>{title}</summary>
      <p>{lead}</p>
      <dl>{items.map(({ id, platform, target, packageLabel, statusNote }) => (
        <div key={id}>
          <dt>{platform}</dt>
          <dd>{target} · {packageLabel} · {statusNote}</dd>
        </div>
      ))}</dl>
      <p className="install-files__notice">
        <strong>{signingNotice.title}.</strong> {signingNotice.description}
      </p>
      <a href={releaseLink.url}>{releaseLink.label}</a>
      <a href={supportLink.url}>{supportLink.label}</a>
    </details>
  );
}
