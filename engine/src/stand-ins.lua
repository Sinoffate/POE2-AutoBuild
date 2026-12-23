-- What Path of Building uses of the libraries that are left out. Files can only be read, and only its own.
local readfile, loadfile, now, compile, jit_opt = readfile, loadfile, now, loadstring, jit.opt.start

local File = {}
File.__index = File
function File:read(what)
	what = tostring(what or "*l"):gsub("%*", "")
	if what:sub(1, 1) == "a" then
		local rest = self.text:sub(self.at)
		self.at = #self.text + 1
		return rest
	end
	if self.at > #self.text then return nil end
	if tonumber(what) then
		local part = self.text:sub(self.at, self.at + tonumber(what) - 1)
		self.at = self.at + #part
		return part
	end
	local stop = self.text:find("\n", self.at, true) or #self.text + 1
	local line = self.text:sub(self.at, stop - 1)
	self.at = stop + 1
	return line
end
function File:lines()
	return function() return self:read("*l") end
end
function File:close() return true end

-- The passive tree is read as text and then run. Nothing else is ever run from text, whatever a build may hold.
local trees = {}
function loadstring(text, name)
	if not trees[text] then return nil, "only its own passive tree can be loaded" end
	return compile(text, name)
end

io = {}
function io.open(name, mode)
	if mode and mode ~= "r" and mode ~= "rb" then return nil, "files can only be read here" end
	-- It wants to hand its updater to a part that does not exist here. The updater is left out of the files.
	local text = name == "UpdateCheck.lua" and "" or readfile(tostring(name))
	if not text then return nil, tostring(name) .. ": No such file or directory", 2 end
	if tostring(name):match("^TreeData/") then trees[text] = true end
	return setmetatable({ text = text, at = 1 }, File)
end
function io.lines(name)
	return assert(io.open(name)):lines()
end
function io.read() end

local function refused() return nil, "not possible here" end
os = { time = function() return math.floor(now()) end, clock = now, getenv = function() end, remove = refused, rename = refused }

jit = { opt = { start = jit_opt }, off = function() end, version = jit.version, version_num = jit.version_num, os = jit.os, arch = jit.arch }

local modules = {
	-- Only used on numbers, to put separators in them.
	["lua-utf8"] = { find = string.find, gsub = string.gsub, reverse = string.reverse, sub = string.sub, match = string.match },
	["lcurl.safe"] = false,
	["lua-profiler"] = false,
	-- For codes, trading and signing in. Loading and calculating never call them.
	base64 = {},
	dkjson = {},
	sha2 = {},
	bit = bit,
	jit = jit,
	-- Only used to recognise the account that a build was imported from, which nobody needs here.
	sha1 = function() return "none" end,
}
function require(name)
	if modules[name] == nil then
		local path = name:gsub("%.", "/")
		for _, file in ipairs({ path .. ".lua", "../runtime/lua/" .. path .. ".lua", "../runtime/lua/" .. path .. "/init.lua" }) do
			local f = loadfile(file)
			if f then
				local made = f(name)
				modules[name] = made == nil and true or made
				return modules[name]
			end
		end
		error("there is no module " .. name)
	end
	return modules[name] or nil
end

-- No build was given on the command line.
arg = {}
