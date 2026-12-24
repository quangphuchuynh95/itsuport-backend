# B04 — Storage

**Not built yet.** Details: [product plan §10](../docs/product-plan.md#attachments-on-s3-compatible-storage). The
[`ObjectStorage` trait](A00-project-framework.md#21-third-party-services) goes in `crates/core`, attachments in `crates/attachments`.

## 1. Rules

- The bucket is private. Uploads and downloads pass through the app; never issue public or presigned URLs.
- Object keys are generated (`attachments/<uuid>`). The client's file name is metadata only.
- The `s3` driver works with any S3-compatible endpoint: endpoint, region, bucket, credentials and path style are config. The
  `local` driver writes to a folder, for development and tests.

## 2. Uploads

1. Check that the caller owns the conversation and that its [chat is open](B05-websocket-protocol.md#7-chat-closing).
2. Enforce the size limit while streaming, detect the type from the content and compute the checksum.
3. Store the object, then record the row. A rejected file is never recorded, and its partial object is removed.

## 3. Downloads

- Allow the owner, or `ticket.view_all`.
- Send `Content-Disposition: attachment`, `X-Content-Type-Options: nosniff` and a restrictive CSP.

## 4. Clean-up

A maintenance job deletes objects never referenced by a message within the configured window, and objects past
`retention.attachments_days` when it is set. By default nothing referenced is deleted.

## 5. Tests

Services use the `local` driver. The `s3` driver is tested against the [dev S3](A01-dev-environment.md#3-dev-services-and-ports),
with a unique key prefix per test. `local-s3` is never used in production.
