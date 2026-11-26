import { mount } from "nsh";
import { NavPage, NavStack, createNavStack } from "nsh/base";
import { CatalogScreen } from "./catalog/CatalogScreen";
import { guestHost } from "./catalog/guest-config";
import { GuestScreen } from "./catalog/GuestScreen";
import { t } from "./i18n";

type Route = "catalog";

function App() {
  const stack = createNavStack<Route>(["catalog"]);
  return (
    <NavStack state={stack} class="flex-1">
      {() => (
        <NavPage title={t().viewer.navCatalog} headerVisible={false}>
          {guestHost === null ? <CatalogScreen /> : <GuestScreen host={guestHost} />}
        </NavPage>
      )}
    </NavStack>
  );
}

mount(App);
