# ProxyX Design

## Overview
A reverse proxy written in Rust that requires authentication before forwarding requests to a backend service.

## Tech Stack
- **Language**: Rust
- **Web Framework**: `axum`
- **HTTP Client/Server**: `hyper`
- **Authentication**: JWT-based cookies
- **Asynchronous Runtime**: `tokio`

## Workflow
1. User accesses `myserverdomain.com:12345`.
2. Proxy checks for a valid `auth_token` cookie.
3. If valid: Request is forwarded to `localhost:4096`.
4. If invalid: User is redirected to `/login`.
5. After successful login, a cookie is set, and the user is redirected back to the original destination.

## Implementation Details
- **Storage**: SQLite (configurable path via `ENV_PROXYX_DATA` or `--db`).
- **Middleware**: Custom Axum middleware to intercept all requests (except `/login`).
- **Proxy Logic**: Uses `hyper` to re-issue the request to the backend and return the response.
