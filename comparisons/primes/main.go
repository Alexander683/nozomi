// Counts the primes below a limit, on every core.
package main

import (
	"fmt"
	"runtime"
	"sync"
	"sync/atomic"
)

func isPrime(n uint64) bool {
	for d := uint64(2); d*d <= n; d++ {
		if n%d == 0 {
			return false
		}
	}
	return n >= 2
}

func main() {
	const limit, step = 20_000_000, 1024
	var next, found atomic.Uint64
	var wg sync.WaitGroup
	for range runtime.NumCPU() {
		wg.Go(func() {
			for {
				start := next.Add(step) - step
				if start >= limit {
					return
				}
				for n := start; n < min(start+step, limit); n++ {
					if isPrime(n) {
						found.Add(1)
					}
				}
			}
		})
	}
	wg.Wait()
	fmt.Println(found.Load(), "primes below", limit)
}
