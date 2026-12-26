.PHONY: dev lint test build release clean hooks

dev:
	./scripts/shield.sh dev

lint:
	./scripts/shield.sh lint

test:
	./scripts/shield.sh test

build:
	./scripts/shield.sh build

release:
	./scripts/shield.sh release "$(VERSION)"

clean:
	./scripts/shield.sh clean

hooks:
	./scripts/shield.sh hooks
