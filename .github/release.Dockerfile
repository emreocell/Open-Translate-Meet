# Packs binaries that the release workflow has already built. The main Dockerfile builds from source.
FROM gcr.io/distroless/cc-debian13:nonroot
ARG TARGETARCH
COPY --chmod=755 $TARGETARCH/otm /otm
COPY --chown=nonroot:nonroot data /data
ENV OTM_DATA_DIR=/data
VOLUME /data
EXPOSE 8080 443 3478/udp 3478/tcp
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s CMD ["/otm", "health"]
ENTRYPOINT ["/otm"]
