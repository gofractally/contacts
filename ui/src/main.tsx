import { QueryClientProvider } from "../vendor/tanstack--react-query.js";
import { createRoot } from "react-dom/client";

import { dock, siblingUrl } from "@psibase/common-lib";

import { livePlugin } from "./lib/live";

import { ThemeProvider } from "../shared/components/theme-provider";
import { queryClient } from "../shared/lib/query-client";
import { Toaster } from "../shared/shadcn/ui/sonner";
import "../shared/styles/globals.css";
import "./touch.css";

import { App } from "./app";

// This page's own app's client plugin: nothing here names a service.
const plugin = livePlugin();
const openSibling = (app: string, path: string) => {
    window.open(siblingUrl(undefined, app, path), "_blank", "noopener,noreferrer");
};

createRoot(document.getElementById("root")!).render(
    <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
        <QueryClientProvider client={queryClient}>
            <App plugin={plugin} dock={dock} openSibling={openSibling} />
            <Toaster />
        </QueryClientProvider>
    </ThemeProvider>,
);
