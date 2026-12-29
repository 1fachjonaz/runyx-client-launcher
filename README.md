<p align="center">
  <img src="app-icon.png" width="112" alt="Runyx Client logo">
</p>

<h1 align="center">Runyx Launcher</h1>

<p align="center">
  The launcher for <b>Runyx Client</b>, a Fabric client for Minecraft.<br>
  It installs Minecraft, Java, Fabric and the right Runyx build, then starts the game.
</p>

<p align="center">
  <a href="https://runyxclient.vercel.app/download">Download</a> &nbsp;|&nbsp;
  <a href="https://runyxclient.vercel.app/">Website</a> &nbsp;|&nbsp;
  <a href="https://discord.gg/UBTAQNDxPe">Discord</a>
</p>

![Home page of the Runyx Launcher](docs/home.png)

> [!NOTE]
> This repository holds the source of **version 1.1.4**, the last release with the original large window (1180 x 720).
> From 1.1.5 on the launcher has a smaller window and a calmer design. The download on the website is always the newest version.

## Features

- **One click to play.** Minecraft, Java, the mod loader and Runyx Client are downloaded and checked for you.
- **Profiles.** Every profile has its own mods, settings and worlds.
- **Mod loaders.** Vanilla, Fabric, Quilt, Forge and NeoForge. Runyx Client itself runs on Fabric and Quilt. Quilt and NeoForge are experimental.
- **Mods and modpacks.** Search Modrinth, add mods to a profile or import a modpack.
- **Cosmetics.** Equip capes, wings, hats and more. Other Runyx players see them in the game.
- **Credits and Mystery Gift.** A daily reward and one free gift every day. Credits are earned, never bought.
- **Skins.** Change your Minecraft skin from the launcher.
- **English and German.**

| Cosmetics | Mystery Gift |
|---|---|
| ![Cosmetics page](docs/cosmetics.png) | ![Mystery Gift page](docs/mystery-gift.png) |

Runyx Client builds in this version: Minecraft 26.4, 26.3, 26.2, 26.1.2 and 1.21.11.

## Build it yourself

You need [Node.js](https://nodejs.org/) 22 or newer, [Rust](https://rustup.rs/) and the
[Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your system. The launcher is made for Windows and Linux.

```sh
git clone https://github.com/1fachjonaz/runyx-client-launcher
cd runyx-client-launcher
npm ci
npm run tauri dev
```

To build an installer without the private update key:

```sh
npm run tauri build -- --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

That line is for Linux, macOS and Git Bash. In PowerShell or cmd, set `createUpdaterArtifacts` to `false` in
`src-tauri/tauri.conf.json` and run `npm run tauri build`.

A build of this version still looks for updates on the Runyx website and will offer the newest launcher.

To look at the interface in a browser with sample data, run `npm run dev` and open
`http://localhost:1420/preview.html?lang=en`.

## How it is built

| Part | Technology |
|---|---|
| Interface | React, TypeScript, Vite |
| Downloads, installation, game start | Rust, Tauri 2 |
| Login | Microsoft device code; the token is kept in the credential store of your system |

```
src/                    interface
  views/                one file per page
  components/           shared parts
  i18n.ts               English and German texts
  preview/              sample data for the browser preview
src-tauri/src/          Rust backend
  install.rs            install, update and repair
  launch.rs             game start
  loaders.rs            mod loaders
  profiles.rs           profiles
  mods.rs, modpack.rs   Modrinth mods and modpacks
  auth.rs               Microsoft and Minecraft login
  net.rs                downloads with checksums
src-tauri/resources/    Runyx Client builds and the version list
public/viewer/          models and pictures of cosmetics and emotes
```

Some internal names still say `mlbclient`. That was the name of the project before Runyx Client, and they stay so that
existing installations keep their accounts, settings and worlds.

## License

Copyright (c) 2026 Emberlynx Group. All rights reserved.

You may read the code, learn from it and build the launcher for yourself. You may not publish it, sell it or use its
code, artwork or name in another product without permission. The full text is in [LICENSE](LICENSE).

Made by Emberlynx Group. Runyx Client is not an official Minecraft product and is not approved by or associated with
Mojang or Microsoft.
