Other tasks go on during an `await`. If one of them wants the same lock, it stops
the whole thread, and then nothing ever lets the lock go.

```nozomi
let async count (total: &Mutex<u32>) =
  let mut held = total.lock
  _ = await Time.sleep (millis 5)
  *held.value += 1

let async main () =
  let total: Mutex<u32> = Mutex.new 0
  await count total
  print total.lock.value
```

Take the lock after waiting, and only for one statement if that is enough:

```nozomi
let async count (total: &Mutex<u32>) =
  _ = await Time.sleep (millis 5)
  *total.lock.value += 1

let async main () =
  let total: Mutex<u32> = Mutex.new 0
  await count total
  print total.lock.value
```

If the value is needed on both sides of the `await`, take the lock twice, or `drop`
the variable that holds it.
