# BlueOffice server image: ASP.NET Core API/worker + headless bo-cli (Rust).
# Build from the repository root:
#   DOCKER_BUILDKIT=1 docker build --secret id=nuget_token,env=GITHUB_PACKAGES_TOKEN -f deploy/Dockerfile -t blueoffice/server:0.6.0 .
# BlueID.AspNetCore comes from GitHub Packages (nuget.config): the token is a build secret, in no image layer.

# ---- bo-cli (Rust, release) ------------------------------------------------
# RUST_IMAGE: CI passes a toolchain matching .github/workflows/ci.yml (dependencies may need a newer rustc than 1.85).
ARG RUST_IMAGE=rust:1.85-bookworm
FROM ${RUST_IMAGE} AS bocli
WORKDIR /src
COPY Cargo.toml Cargo.lock deny.toml ./
COPY crates crates
COPY assets assets
# bo-hostile embeds corpus samples (include_bytes!).
COPY tests/corpus tests/corpus
# bo-ui embeds the UI strings and design tokens.
COPY packages/i18n/src/locales packages/i18n/src/locales
COPY packages/ui/src/iconLibrary/data.json packages/ui/src/iconLibrary/data.json
COPY packages/ui/src/tokens/tokens.json packages/ui/src/tokens/tokens.json
# The workspace lists the desktop shells as members; they are needed to resolve the workspace.
COPY apps/desktop/src-tauri apps/desktop/src-tauri
COPY apps/native-win apps/native-win
RUN cargo build --release --locked -p bo-cli

# ---- .NET publish ------------------------------------------------------------
FROM mcr.microsoft.com/dotnet/sdk:10.0 AS dotnet
WORKDIR /src
COPY nuget.config global.json ./
COPY apps/server apps/server
RUN --mount=type=secret,id=nuget_token,env=GITHUB_PACKAGES_TOKEN dotnet restore apps/server/BlueOffice.Api/BlueOffice.Api.csproj
RUN dotnet publish --no-restore apps/server/BlueOffice.Api/BlueOffice.Api.csproj -c Release -o /out /p:UseAppHost=false

# ---- runtime -----------------------------------------------------------------
FROM mcr.microsoft.com/dotnet/aspnet:10.0
RUN apt-get update && apt-get install -y --no-install-recommends curl tzdata && rm -rf /var/lib/apt/lists/* \
    && groupadd --system blueoffice && useradd --system --gid blueoffice --home /app blueoffice \
    && mkdir -p /data && chown blueoffice:blueoffice /data
WORKDIR /app
COPY --from=dotnet /out ./
COPY --from=bocli /src/target/release/bo-cli /usr/local/bin/bo-cli
ENV ASPNETCORE_URLS=http://+:8080 \
    ASPNETCORE_ENVIRONMENT=Production \
    BoCli__ExecutablePath=/usr/local/bin/bo-cli \
    TZ=Asia/Ho_Chi_Minh
USER blueoffice
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --retries=3 CMD curl -fsS http://localhost:8080/health || exit 1
ENTRYPOINT ["dotnet", "BlueOffice.Api.dll"]
