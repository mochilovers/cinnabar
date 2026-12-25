-- constants of every kind luajit dumps, and most of its opcodes
local ffi_i, ffi_u, ffi_c = -5LL, 0x1234567890ABCDEFULL, 12i
local nums = { 0, -1, 70000, -70000, 4294967296, 0.25, -2.5e-7, 1/0 }
local mixed = { "a", false, true, 3, 1.5, key = "value", [2.5] = "half", ["tab\tbed"] = 1 }
local text = "line\nbreak \"quoted\" \0 zero and a long tail past forty characters"
local nothing = nil

local counter = 0
local function bump(by)
  counter = counter + (by or 1)
  counter = "now a string"
  counter = 7
  counter = true
  return counter
end

local function walk(t, ...)
  local all = { ... }
  local out = {}
  for k, v in pairs(t) do
    if type(v) == "number" and v > 1 and v ~= 3 then
      out[#out + 1] = -v % 7 ^ 2
    elseif v == "a" or v == nil then
      out[k] = not v
    end
  end
  for i, v in ipairs(all) do out[i] = v .. "!" end
  local i = 0
  while i < 3 do
    i = i + 1
    if i == 2 then goto done end
  end
  ::done::
  return #out, select("#", ...), unpack(all)
end

return walk(mixed, bump(), ffi_i, ffi_u, ffi_c, nums, text, nothing)
