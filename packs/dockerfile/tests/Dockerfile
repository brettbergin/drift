# Build the app.
FROM rust:1.90 AS build
ARG VERSION=0.1.0
ENV PATH="/app/bin:$PATH"
WORKDIR /app
COPY --from=build /src/target /app
RUN cargo build --release && \
    strip target/release/drift
EXPOSE 8080
CMD ["drift", "--serve"]
