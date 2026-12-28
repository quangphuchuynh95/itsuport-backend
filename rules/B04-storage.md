# B04 — Storage

Details: [product plan §10](../docs/product-plan.md#attachments-on-s3-compatible-storage). The
[`ObjectStorage` trait](A00-project-framework.md#21-third-party-services) is in `crates/core`, attachments are in `crates/attachments`.

## 1. Rules

- The bucket is private. Uploads and downloads pass through the app; never issue public or presigned URLs.
- Object keys are generated (`attachments/<uuid>`). The client's file name is metadata only.
- The `s3` driver works with any S3-compatible endpoint: endpoint, region, bucket, credentials and path style are config. The
  `local` driver writes to a folder, for development and tests.

## 2. Uploads

1. Check that the caller owns the conversation and that its [chat is open](B05-websocket-protocol.md#7-chat-closing).
2. Read the file up to the size limit, detect the type from the content and compute the checksum. PNG, JPEG, GIF, WebP and
   UTF-8 text are accepted.
3. Record the row as `pending`, store the object, then mark the row `stored`. The clean-up finds what a crash leaves behind.

## 3. Downloads

- Allow the owner, or `ticket.view_all`, if they may see the [project](B10-projects.md#2-access).
- Send `Content-Disposition: attachment`, `X-Content-Type-Options: nosniff` and a restrictive CSP.

## 4. Clean-up

A maintenance job deletes objects never referenced by a message within the configured window, and objects past
`retention.attachments_days` when it is set. By default nothing referenced is deleted.

## 5. Tests

Services use the `local` driver. The `s3` driver is tested against the [dev S3](A01-dev-environment.md#3-dev-services-and-ports),
with a unique key prefix per test. `local-s3` is never used in production.
