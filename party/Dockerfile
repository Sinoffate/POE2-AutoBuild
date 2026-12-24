# The party server and nothing else: no shell, no package manager, no system libraries.
# .github/pack-server.sh puts the files here in a folder for each processor, and builds nothing in the container.
FROM scratch
ARG TARGETARCH
LABEL org.opencontainers.image.source=https://github.com/Sinoffate/POE2-AutoBuild
LABEL org.opencontainers.image.description="Party server for POE2 AutoBuild"
LABEL org.opencontainers.image.licenses=MIT
COPY --chmod=755 ${TARGETARCH}/party-server /
COPY --chmod=644 ${TARGETARCH}/LICENSE ${TARGETARCH}/LICENSES-libraries.txt /
# An empty folder that belongs to the server's user. A volume that is put here takes that over.
COPY --chown=10001:10001 --chmod=700 data /data
USER 10001:10001
VOLUME /data
EXPOSE 7777
ENTRYPOINT ["/party-server"]
