import { SITE_CONTENT } from '../content/site';
import './Status.css';

export function Status() {
  const { title, lead, items, support } = SITE_CONTENT.status;
  return (
    <section id="status" className="section-container install-files" aria-labelledby="install-title">
      <h2 id="install-title">{title}</h2>
      <p>{lead}</p>
      <table aria-labelledby="install-title">
        <thead><tr>
          <th scope="col">운영체제</th><th scope="col">지원 환경</th>
          <th scope="col">설치 파일</th><th scope="col">서명 및 검증</th>
        </tr></thead>
        <tbody>{items.map(({ platform, target, packageLabel, statusNote }) => (
          <tr key={platform}>
            <th scope="row">{platform}</th>
            <td data-label="지원 환경">{target}</td>
            <td data-label="설치 파일">{packageLabel}</td>
            <td data-label="서명 및 검증">{statusNote}</td>
          </tr>
        ))}</tbody>
      </table>
      <p>Windows와 Linux에서 설치 경고가 뜰 수 있습니다. 실행 전 릴리스의 <code>SHA256SUMS.txt</code>와 파일 해시를 비교하세요.</p>
      <div className="actions">
        <a className="cta" href={SITE_CONTENT.releases}>최신 릴리스 받기 <span aria-hidden="true">↗</span></a>
        <a href={support}>지원 범위와 검증 상태 보기 <span aria-hidden="true">↗</span></a>
      </div>
    </section>
  );
}
