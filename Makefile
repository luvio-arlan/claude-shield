.PHONY: dev lint test build release hooks

dev:
	./scripts/shield.sh dev

lint:
	./scripts/shield.sh lint

test:
	./scripts/shield.sh test

build:
	./scripts/shield.sh build

release:
	./scripts/shield.sh release $(VERSION)

hooks:
	./scripts/shield.sh hooks
