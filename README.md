# Fullmoon PatchBukkit

A production-tested fork of [Pumpkin-MC/PatchBukkit](https://github.com/Pumpkin-MC/PatchBukkit) — the compatibility layer for running **Bukkit, Spigot, and Paper** `.jar` plugins on [Fullmoon Pumpkin](https://github.com/fullmoon-network/fullmoon-pumpkin).

## What This Fork Adds
- **WIT `v0.2` Parity with Fullmoon Pumpkin**: Synced against all 47 canonical WIT files in `fullmoon-network/fullmoon-pumpkin`, including `death-source`, mutable `entity-death` drops, and `item-stack.get-components`.
- **Command Routing Fixes**: Clean slash-command registration and forwarding (`CommandBridge`) verified with WorldEdit, CoreProtect, VaultUnlocked, and multi-plugin setups.
- **ARM64 (AArch64) Linux Production Build**: Verified on Oracle ARM64 Neoverse-N1 running Java 25 behind Velocity 4.4.2.

## Layout
- `rust/`: Native Rust host/guest bridge (`libpatchbukkit.so`) interfacing with Pumpkin's plugin runtime via `wit-bindgen` and JNI.
- `java/patchbukkit/`: Embedded Java bootstrap & Bukkit/Paper API adapter (`patchbukkit.jar`).
- `proto/`: Protobuf bridge schemas shared between Rust and Java.

## Quick Start
1. Build `fullmoon-pumpkin` from [fullmoon-network/fullmoon-pumpkin](https://github.com/fullmoon-network/fullmoon-pumpkin).
2. Build `patchbukkit.jar` from `java/patchbukkit/` and place it in `rust/resources/jassets/patchbukkit.jar`.
3. Build `libpatchbukkit.so` from `rust/`:
   ```bash
   cd rust && cargo build --release
   ```
4. Drop `libpatchbukkit.so` into your Pumpkin server's `plugins/` directory and place your Bukkit/Paper `.jar` plugins into `plugins/data/` (or the configured PatchBukkit plugin folder).

---

## Credits & Upstream Attribution
All credit for the original architecture, bridge design, and Bukkit/Paper compatibility layer goes to the **[Pumpkin-MC/PatchBukkit](https://github.com/Pumpkin-MC/PatchBukkit)** and **[Pumpkin-MC/Pumpkin](https://github.com/Pumpkin-MC/Pumpkin)** maintainers and contributors. This fork only extends their work for production deployment and WIT alignment.

Licensed under the **GNU General Public License v3.0 (GPL-3.0)** (see `LICENSE`).
