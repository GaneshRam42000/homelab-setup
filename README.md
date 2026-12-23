# Homelab Setup

Containerized homelab services under `Repository/0.0.1/`, standardized to run on **Podman** (via `podman compose`) and **Docker** (via `docker compose`).

## Services

- **Networking & Access:** `cloudfared`, `duckdns`, `PiHole` (with `unbound`), `wg-easy`, `Wireguard`
- **Dashboards & Admin:** `Hiemdall`, `Homepage`, `portainer`
- **Media & Downloads:** `Jellyfin`, `Jellyseer`, `media-stream` (`sonarr`, `radarr`, `prowlarr`, `qbittorrent`, `bazarr`, `seerr`), `Prowlarr`, `Qbitorrent`, `Radarr`, `Sonarr`, `Jackett`
- **Files, Photos & Dev:** `File-browser`, `Filezilla`, `Immich`, `neko`, `Nextcloud`, `syncthing`, `code-server`

> **Note on overlapping stacks & ports:**
> - `media-stream` duplicates standalone `Prowlarr`, `Qbitorrent`, `Radarr`, `Sonarr`, and `Jellyseer` (same container names/ports). Run either `media-stream` **or** the standalone services.
> - `wg-easy` and `Wireguard` both bind `51820/udp`.
> - `Filezilla` and `Homepage` both default to port `3000/tcp`.
> - `Hiemdall` and `neko` both default to port `8081/tcp`.
>
> Override the port variable in the service's `.env` file if running conflicting services together.

## Configuration Standards

Every service directory contains:
- `docker-compose.yaml` — Compose Spec format (no `version:`), mapping `environment:`, `lscr.io/linuxserver/...` images, `:z` SELinux shared mount labels, `TZ: ${TZ:-UTC}`, and `restart: unless-stopped`.
- `.env.example` — committed template with `CHANGE_ME` placeholders for secrets.
- `.env` — local runtime configuration (ignored by `.gitignore`).

### Podman vs Docker Notes
- **Rootless Podman:** Set `PUID=0` and `PGID=0` in `.env` so container files stay owned by your host user. `media-stream` also includes a commented `userns_mode: keep-id` line (Podman-only; leave commented for Docker).
- **SELinux:** Bind mounts use `:z` (shared relabel), which works on both Podman and Docker and is ignored on non-SELinux hosts.
- **`~/` paths:** Base config paths use `~/Homelab/...` (planned to become `${BASE_DATA_DIR}` later). If your Compose version does not expand `~` inside `.env`, replace `~` with `$HOME` or an absolute path.

## Quick Start

1. Copy `.env.example` to `.env` in each service directory you want to run and fill in secrets:
   ```bash
   cp Repository/0.0.1/PiHole/.env.example Repository/0.0.1/PiHole/.env
   ```
2. Start a service with either Podman or Docker:
   ```bash
   podman compose -f Repository/0.0.1/PiHole/docker-compose.yaml --env-file Repository/0.0.1/PiHole/.env up -d
   # or
   docker compose -f Repository/0.0.1/PiHole/docker-compose.yaml --env-file Repository/0.0.1/PiHole/.env up -d
   ```

## Optional: Initial Host Setup (Raspberry Pi OS / Debian)

- Flash Raspberry Pi OS, connect to the network, enable `ssh`, and expand storage via `raspi-config`.
- Update packages: `sudo apt-get update && sudo apt-get upgrade -y`.
- Optional browser management via Cockpit:
  ```bash
  sudo apt-get install cockpit
  sudo systemctl status cockpit.socket
  sudo systemctl enable --now cockpit.socket
  ```
  Access at `https://<LOCAL_IP_ADDR>:9090/`.
- Install Docker (see [official docs](https://docs.docker.com/engine/install/debian/#install-using-the-convenience-script)) or Podman (`sudo apt-get install podman podman-compose`).

## Setup Using the Script

```bash
chmod +x setup.sh
./setup.sh
```

`setup.sh` auto-detects `podman compose` or `docker compose`, copies `.env.example` to `.env` if missing, and starts the default core services (`PiHole`, `Jellyfin`, `Nextcloud`).
