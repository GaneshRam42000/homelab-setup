#!/bin/bash
set -euo pipefail

# Update system packages (comment out on non-Debian derivatives)
# sudo apt-get update && sudo apt-get upgrade -y

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/Repository/0.0.1"

if command -v podman >/dev/null 2>&1 && podman compose version >/dev/null 2>&1; then
    COMPOSE=(podman compose)
elif command -v docker >/dev/null 2>&1 && docker compose version >/dev/null 2>&1; then
    COMPOSE=(docker compose)
else
    echo "Neither 'podman compose' nor 'docker compose' was found."
    echo "Install Podman or Docker first (Docker: https://docs.docker.com/engine/install/)."
    exit 1
fi

SERVICES=(
    PiHole
    Jellyfin
    Nextcloud
)

for service in "${SERVICES[@]}"; do
    service_dir="${REPO_DIR}/${service}"
    if [[ ! -f "${service_dir}/.env" && -f "${service_dir}/.env.example" ]]; then
        cp "${service_dir}/.env.example" "${service_dir}/.env"
        echo "Created ${service_dir}/.env from .env.example — review values before running in production."
    fi

    echo "******** Starting ${service} ********"
    "${COMPOSE[@]}" -f "${service_dir}/docker-compose.yaml" --env-file "${service_dir}/.env" up -d
    echo "*************************************"
done
