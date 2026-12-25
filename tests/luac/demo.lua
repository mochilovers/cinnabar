local greeting = "hello"
local count, ratio = 3, 0.5
local big = 1e100

local function add(a, b)
  return a + b + count
end

function shout(name, ...)
  local t = { 1, 2, 3, name = name, [10] = true }
  for i = 1, #t do
    print(greeting, name, t[i], ratio)
  end
  local inner = function(x) return x * big end
  return inner(add(1, 2)), ...
end

return shout("world")
