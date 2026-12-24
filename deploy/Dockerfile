# The app as one static binary, run as a non-root user.
#   docker build -f deploy/Dockerfile -t itsuport-backend .
FROM rust:1.100.1-alpine3.25 AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN cargo build --release --locked --bin app

FROM alpine:3.25
RUN apk add --no-cache ca-certificates \
	&& adduser -D -H -u 10001 app \
	&& install -d -o app -g app /data/db
COPY --from=build /src/target/release/app /usr/local/bin/app
USER app
EXPOSE 3520
ENTRYPOINT ["app"]
CMD ["serve"]
