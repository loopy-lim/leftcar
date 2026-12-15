import { mount } from "nsh";
import { RemoteScreen } from "../src/components/RemoteScreen";

mount(() => (
  <RemoteScreen
    computer={{ name: "Studio", host: "studio.local", port: 7777 }}
    display={{ name: "Display", index: 0, width: 1920, height: 1080 }}
  />
));
