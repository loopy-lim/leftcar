import { Canvas, token } from "nsh";

export function FrameMark() {
  return (
    <Canvas style={{ width: 28, height: 28, pointerEvents: "none" }} draw={(cx) => {
      cx.fillStyle = token("mark");
      cx.beginPath();
      cx.roundRect(0, 0, 28, 28, 7);
      cx.fill();
      cx.strokeStyle = token("mark-line");
      cx.lineWidth = 1.6;
      cx.beginPath();
      cx.roundRect(5, 6, 13, 10, 1.5);
      cx.stroke();
      cx.fillStyle = token("mark-ink");
      cx.beginPath();
      cx.roundRect(11, 12, 12, 10, 1.5);
      cx.fill();
    }} />
  );
}

export function DisplaySketch() {
  return (
    <Canvas style={{ width: 164, height: 100, pointerEvents: "none" }} draw={(cx) => {
      const frame = (x: number, y: number, width: number, height: number, radius: number) => {
        cx.beginPath();
        cx.roundRect(x, y, width, height, radius);
        cx.fill();
        cx.stroke();
      };
      cx.strokeStyle = token("strong");
      cx.fillStyle = token("card");
      cx.lineWidth = 1.5;
      frame(14, 10, 116, 72, 6);
      cx.beginPath();
      cx.moveTo(72, 82);
      cx.lineTo(72, 91);
      cx.moveTo(52, 91);
      cx.lineTo(92, 91);
      cx.stroke();
      cx.fillStyle = token("subtle");
      cx.fillRect(20, 16, 104, 60);
      cx.fillStyle = token("card");
      cx.strokeStyle = token("border");
      cx.lineWidth = 1;
      frame(37, 25, 69, 42, 4);
      cx.fillStyle = token("line");
      cx.fillRect(38, 35, 67, 1);
      cx.fillRect(53, 36, 1, 30);
      for (const x of [43, 48, 53]) cx.fillRect(x, 29, 3, 3);
      cx.fillStyle = token("live-border");
      cx.fillRect(60, 43, 36, 4);
      cx.fillStyle = token("border");
      cx.fillRect(60, 52, 27, 3);
      cx.strokeStyle = token("strong");
      cx.fillStyle = token("card");
      cx.lineWidth = 1.5;
      frame(115, 36, 33, 58, 6);
      cx.fillStyle = token("live-subtle");
      cx.fillRect(119, 42, 25, 44);
      cx.fillStyle = token("live");
      cx.fillRect(126, 89, 11, 1.5);
    }} />
  );
}
