FROM node:24-trixie AS node
FROM oven/bun:1 AS bun

FROM mcr.microsoft.com/devcontainers/rust:1-trixie

USER root

# Node.js
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules

RUN ln -sf /usr/local/lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
    && ln -sf /usr/local/lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx

# Bun
COPY --from=bun /usr/local/bin/bun /usr/local/bin/bun

RUN ln -sf /usr/local/bin/bun /usr/local/bin/bunx

# System dependencies
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        just \
        git \
        curl \
        jq \
        ripgrep \
        fd-find \
        sqlite3 \
        libsqlite3-dev \
        libssl-dev \
        pkg-config \
        build-essential \
        ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# AI development tools
RUN npm install -g --ignore-scripts \
        @earendil-works/pi-coding-agent \
    && npm install -g \
        @fission-ai/openspec

USER vscode
