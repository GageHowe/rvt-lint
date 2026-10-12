#!/bin/bash
set -e

# Colors
GREEN='\033[0;32m'
RED='\033[0;31m'
NC='\033[0m' # No Color

FAILED_TESTS=0

echo -e "Running regression tests..."

# Helper function
run_test_group() {
    local dir=$1
    local expected_exit=$2
    local description=$3

    echo "Testing $description..."
    
    shopt -s globstar
    for file in "$dir"/**/*.rvt; do
        [ -e "$file" ] || continue
        echo -n "  Testing $(basename "$file")... "
        
        if cargo run --quiet --release -- "$file" > /dev/null 2>&1; then
            exit_code=0
        else
            exit_code=1
        fi

        if [ $exit_code -eq $expected_exit ]; then
            echo -e "${GREEN}OK${NC}"
        else
            echo -e "${RED}FAIL${NC} (expected exit $expected_exit, got $exit_code)"
            FAILED_TESTS=$((FAILED_TESTS + 1))
        fi
    done
}

# 1. Test should-pass
run_test_group "test-scripts/should-pass" 0 "should-pass scripts"

# 2. Test should-fail
run_test_group "test-scripts/should-fail" 1 "should-fail scripts"

if [ $FAILED_TESTS -eq 0 ]; then
    echo -e "\n${GREEN}All regression tests passed!${NC}"
    exit 0
else
    echo -e "\n${RED}$FAILED_TESTS tests failed.${NC}"
    exit 1
fi
