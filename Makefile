.PHONY: test-integ-up test-integ-down

# quant-core is a pure math library — no external dependencies for BDD
test-integ-up:
	@echo "quant-core: no infrastructure to bring up (pure math library)"

test-integ-down:
	@echo "quant-core: no infrastructure to tear down (pure math library)"
