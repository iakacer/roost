// Builds the installer to publish. Rust writes the path of every dependency into the program, and
// with it the user name of whoever built it: replace the home folder, then check that it is gone.
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { homedir } from "node:os";

const home = homedir();
const env = { ...process.env, CARGO_ENCODED_RUSTFLAGS: `--remap-path-prefix=${home}=home` };
const { status } = spawnSync("npm run tauri build", { stdio: "inherit", shell: true, env });
if (status !== 0) process.exit(status ?? 1);

const exe = process.platform === "win32" ? ".exe" : "";
const dir = `${process.env.CARGO_TARGET_DIR ?? "src-tauri/target"}/release`;
for (const name of ["roost", "roost-hold"]) {
  const program = readFileSync(`${dir}/${name}${exe}`);
  if (program.includes(home) || program.includes(home.replaceAll("\\", "/"))) {
    console.error(`${name}${exe} contains the path of your home folder: don't publish this build.`);
    process.exit(1);
  }
}
console.log("ok: no home folder path in the programs");
