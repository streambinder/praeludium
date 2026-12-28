# ---- app build ----
FROM node:24-alpine AS app
WORKDIR /app
COPY app/package.json app/package-lock.json ./
RUN npm ci
COPY app ./
RUN npm run build

# ---- backend build ----
FROM rust:1-alpine3.24 AS build
WORKDIR /src
RUN apk add --no-cache musl-dev=1.2.6-r3
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/src ./src
COPY backend/templates ./templates
COPY backend/static ./static
COPY backend/locales ./locales
RUN cargo build --release --locked \
  && mkdir -p /out/data \
  && cp target/release/praeludium /out/praeludium

# ---- runtime ----
FROM gcr.io/distroless/static:nonroot
COPY --from=build --chown=nonroot:nonroot /out/praeludium /praeludium
COPY --from=build --chown=nonroot:nonroot /out/data /data
COPY --from=app --chown=nonroot:nonroot /app/dist /app-dist
USER nonroot
EXPOSE 8080
VOLUME /data
HEALTHCHECK --interval=30s --timeout=5s CMD ["/praeludium", "-healthcheck"]
ENTRYPOINT ["/praeludium"]
