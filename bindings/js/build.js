// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

// Builds the package: compiles the crate rstx-wasm for
// wasm32-unknown-unknown, generates its JavaScript bindings into dist/
// with wasm-bindgen (the version in Cargo.lock: cargo install
// wasm-bindgen-cli --version VERSION), and copies the license files.
//
// Environment: CARGO (default cargo), WASM_BINDGEN (default wasm-bindgen).
import { execFileSync } from "node:child_process";
import { cpSync, rmSync } from "node:fs";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url));
const root = fileURLToPath(new URL("../../", import.meta.url));
const run = (command, args) => execFileSync(command, args, { cwd: root, stdio: "inherit" });

run(process.env.CARGO ?? "cargo", ["build", "-p", "rstx-wasm", "--target", "wasm32-unknown-unknown", "--release"]);
rmSync(`${here}/dist`, { recursive: true, force: true });
run(process.env.WASM_BINDGEN ?? "wasm-bindgen", [
  "--target", "web",
  "--out-dir", `${here}/dist`,
  `${root}/target/wasm32-unknown-unknown/release/rstx_wasm.wasm`,
]);
for (const name of ["COPYRIGHT.md", "LICENSE-APACHE", "LICENSE-MIT", "LICENSES"]) {
  cpSync(`${root}/${name}`, `${here}/${name}`, { recursive: true });
}
