FROM scratch

ARG TARGETARCH
COPY --chmod=0555 image-bin/cheetah-linux-${TARGETARCH} /cheetah
COPY LICENSE THIRD_PARTY_NOTICES.md /licenses/

EXPOSE 8080
USER 65532:65532
ENTRYPOINT ["/cheetah"]
