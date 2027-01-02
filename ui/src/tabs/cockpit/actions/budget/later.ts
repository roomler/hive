// A component that is loaded after the page shows, which says so where it does not load: the daemon went away, or it is of
// another build by now.

import { type AsyncComponentLoader, type Component, defineAsyncComponent, h } from "vue";

const DID_NOT_LOAD = "This part of the page did not load. Load the page again.";

/** The component that `load` gives once it came. */
export const later = <T extends Component>(load: AsyncComponentLoader<T>): T => defineAsyncComponent({ loader: load, errorComponent: { render: () => h("p", { class: "alarm", role: "status" }, DID_NOT_LOAD) } });
