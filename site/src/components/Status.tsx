import { SITE_CONTENT } from '../content/site';
import './Status.css';

export function Status() {
  const { items, supportLink } = SITE_CONTENT.status;
  return (
    <details id="status" className="install-files">
      <summary>내 기기에 맞는 설치 파일</summary>
      <dl>{items.map(({ title, status }) => (
        <div key={title}><dt>{title}</dt><dd>{status}</dd></div>
      ))}</dl>
      <a href={supportLink.url}>{supportLink.label}</a>
    </details>
  );
}
