import react, { reactCompilerPreset } from "@vitejs/plugin-react";
import babel from "@rolldown/plugin-babel";
import { defineConfig } from "vite";

// https://vite.dev/config/
export default defineConfig({
    plugins: [react(), babel({ presets: [reactCompilerPreset()] })],
    server: {
        // Forward /hello to the Rust backend so the browser sees one origin (no CORS)
        proxy: {
            "/api": "http://localhost:3000",
        },
    },
});
