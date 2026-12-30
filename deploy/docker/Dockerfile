# The release workflow supplies a tested native server for each platform.
# Only the CA bundle needs a build step, so neither target uses emulation.
FROM --platform=$BUILDPLATFORM debian:trixie-slim AS certificates
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates

FROM debian:trixie-slim
ARG TARGETARCH
WORKDIR /app
COPY --from=certificates /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --chmod=755 ${TARGETARCH}/toolsite-server /usr/local/bin/toolsite
COPY ${TARGETARCH}/LICENSE* ${TARGETARCH}/APPLICATION-EXCEPTION.md ${TARGETARCH}/LICENSING.md /usr/share/doc/toolsite/
COPY ${TARGETARCH}/assets/fonts /usr/share/doc/toolsite/assets/fonts/
COPY ${TARGETARCH}/examples/mqtt-broker/rumqttd /usr/share/doc/toolsite/examples/mqtt-broker/rumqttd/
ENV TOOLSITE_DATA_DIR=/data PORT=8080
EXPOSE 8080
CMD ["toolsite"]
