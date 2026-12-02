<img src="web/public/still-ray.svg" align="right" width="88" height="88" alt="">

# SloRAY

[简体中文](README.zh-CN.md)

[![CI for pushes to main](https://github.com/HelixCopex/sloray-blog/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/HelixCopex/sloray-blog/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush)
[![Availability of the maintainer's blog](https://img.shields.io/website?url=https%3A%2F%2Fblog.sloray.com%2F&label=blog.sloray.com&up_message=online&down_message=offline)](https://blog.sloray.com/)

SloRAY (静缐博客 in Chinese) is a **dynamic blogging framework** with a focused, responsibility-scoped backend and a bundled, ready-to-use frontend in Material Design style.

Our goal: let as many people as possible enjoy writing without platform lock-in. Deployment is designed so that writers of all backgrounds can get started as quickly as possible with the help of LLMs, while keeping performance high and maintenance convenient.

**It suits**: writers of text and image content who want to try a self-hosted platform for the first time, with light theme customization.

**It is not for**: CMS content managers who need highly customized features, or system maintainers who need to add a blog to an existing production environment.

A large part of the frontend–backend integration layer was built together with LLMs. Bugs that tests did not cover may remain; reviews and bug reports are welcome!

## Features

- Lighthouse scores all green out of the box
- Markdown editor with live preview
- S3-compatible image manager
- Lightbox albums, notice bars, and other extended rendering features
- Built-in comment system with invisible CAPTCHA and GitHub email verification (thread-style!)
- Dock-based interaction that works well on screens of all sizes
- Search that helps filter information quickly

### Planned features

In order:

- [ ] **A TUI deployment wizard that pulls and configures everything with one script**
- [ ] External web pages and GitHub project cards
- [ ] Author profile card shown on demand
- [ ] Music player
- [ ] A better way to inject custom CSS
- [ ] Built-in image hosting
- [ ] More home-page and page widgets (TBD)
- [ ] MySQL and built-in SQLite compatibility checks

## Deployment, updates, and uninstall

Try the [deployment guide (中文)](docs/deployment.md) to get started.

## Security

Security problems in dynamic web services are becoming more serious as LLMs advance. Read the [security guide (中文)](SECURITY.md) to learn how this project checks for vulnerabilities, and harden your deployment before going live.

## Development

Given limited personal capacity, development and testing of this project target:

- Database: PostgreSQL
- Middleware: Nginx
- Static assets: S3-compatible bucket

The future goal is a TUI that guides configuration before deployment and enables modules as needed.

See the [development guide (中文)](docs/development.md) to develop locally and contribute. Thank you for your support!

## License

Distributed under the [MIT License](LICENSE).
