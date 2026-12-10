import { Hero } from './components/Hero';
import { Status } from './components/Status';
import { Footer } from './components/Footer';

function App() {
  return (
    <>
      <Hero />
      <main className="setup-area section-container">
        <section className="first-connection" id="start" aria-labelledby="start-title" tabIndex={-1}>
          <h2 id="start-title">처음 연결하기</h2>
          <ol>
            <li><h3>두 기기에 설치</h3><p>컴퓨터에는 Host, Android에는 Viewer.</p></li>
            <li><h3>QR로 연결</h3><p>같은 네트워크에서 QR을 찍고 컴퓨터에서 승인하세요. 연결 코드도 쓸 수 있어요.</p></li>
            <li><h3>화면 열기</h3><p>볼 모니터를 고르세요. 원격 조작은 컴퓨터가 따로 허용해야 해요.</p></li>
          </ol>
        </section>
        <Status />
      </main>
      <Footer />
    </>
  );
}

export default App;
