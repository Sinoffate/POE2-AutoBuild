-- The few things the app asks of Path of Building.
bridge = {}

-- The first four are what a save also writes down about damage.
local KEYS = { "TotalDPS", "CombinedDPS", "AverageDamage", "CombinedAvg", "Life", "Mana", "EnergyShield", "Armour", "Evasion", "PhysicalMaximumHitTaken" }
local function totals(out)
	local t = {}
	local function add(name, v)
		-- Neither endless nor "not a number", which JSON cannot hold.
		if type(v) == "number" and v == v and math.abs(v) < 1e300 then t[name] = v end
	end
	for _, k in ipairs(KEYS) do add(k, out[k]) end
	if out.Minion then
		add("MinionTotalDPS", out.Minion.TotalDPS)
		add("MinionCombinedDPS", out.Minion.CombinedDPS)
	end
	-- For skills with a cooldown and the like, "CombinedDPS" is really the damage of one use.
	local main = build.calcsTab.mainEnv.player.mainSkill
	if not main or not main.activeEffect.statSet.skillFlags.showAverage then
		add("DPS", out.CombinedDPS)
	elseif (out.TotalDPS or 0) > 0 then
		add("DPS", out.TotalDPS + (out.TotalDotDPS or 0))
	else
		add("PerUse", out.CombinedAvg or out.AverageDamage)
	end
	return t
end

-- Path of Building shows its problems in its window. Here they become errors.
local function check()
	local wrong = __mainObject__.promptMsg
	if not wrong then return end
	__mainObject__.promptMsg = nil
	wrong = tostring(wrong):gsub("%^x%x%x%x%x%x%x", ""):gsub("%^%d", ""):gsub("%s+", " ")
	error(wrong:sub(1, 300), 0)
end
local function frame()
	runCallback("OnFrame")
	check()
end
check()

-- Only the numbers of the chosen skill. Path of Building also works out its Calcs page, its own comparison, and every
-- other skill to warn about costs. That is most of the time, and nothing here reads it from a pass that is not the last.
local function quick(work)
	local calcs = build.calcsTab.calcs
	local output, comparison = calcs.buildOutput, calcs.getMiscCalculator
	calcs.getMiscCalculator = function() end
	calcs.buildOutput = function(of, mode)
		if mode ~= "MAIN" then return { player = { output = {} } } end
		local env = calcs.initEnv(of, mode)
		calcs.perform(env)
		return env
	end
	local ok, wrong = pcall(work)
	calcs.buildOutput, calcs.getMiscCalculator = output, comparison
	if not ok then error(wrong, 0) end
end
-- Some builds only settle the second time, when one part feeds back into another. With `rough`, only the numbers of the
-- chosen skill are right after it, and a full one has to follow before anything else is asked.
local function settle(rough)
	local function pass()
		build.buildFlag = true
		frame()
	end
	quick(pass)
	if rough then quick(pass) else pass() end
	return build.calcsTab.mainOutput
end

local function item(text, slot)
	local i = new("Item"):Item(text)
	if not i.base then error("this item is not known", 0) end
	if not build.itemsTab.slots[slot] or not build.itemsTab:IsItemValidForSlot(i, slot) then error("this item does not fit there", 0) end
	i:BuildModList()
	return i
end
local function equip(text, slot)
	local tab, i = build.itemsTab, item(text, slot)
	tab:AddItem(i, true)
	tab.slots[slot]:SetSelItemId(i.id)
	tab:PopulateSlots()
end

-- What one skill does by itself: all that is needed to work out a round of several skills.
local SKILL = { "TotalDPS", "ImpaleDPS", "Speed", "Cooldown", "Repeats", "HitTime", "Duration", "TotalDot", "IgniteDPS", "IgniteDuration", "BleedDPS", "BleedDuration", "PoisonDPS", "PoisonDuration", "CullMultiplier", "ReservationDpsMultiplier" }
local function numbers(env)
	local t, out, main = {}, env.player.output, env.player.mainSkill
	local function add(name, v)
		if type(v) == "number" and v == v and math.abs(v) < 1e300 then t[name] = v end
	end
	for _, k in ipairs(SKILL) do add(k, out[k]) end
	-- Uses each second if there were no cooldown. Attacks have one for each hand, and take turns.
	local a, b = (out.MainHand or {}).CastRate, (out.OffHand or {}).CastRate
	add("Rate", out.CastRate or a and b and 2 / (1 / a + 1 / b) or a or b)
	if env.minion then add("MinionCombinedDPS", env.minion.output.CombinedDPS) end
	local flags, data = main.activeEffect.statSet.skillFlags, main.skillData
	for name, on in pairs({ PerUse = data.showAverage, Triggered = data.triggered, Totem = flags.totem, Held = main.skillTypes[SkillType.Channel], Reload = out.ReloadTime }) do
		if on then t[name] = 1 end
	end
	return t
end

-- The skills of the rotation as this character has them, by their place in it.
local rotation = {}
local function worth(s, env)
	local known = GlobalCache.cachedData.MAIN[cacheSkillUUID(s, env)]
	local n = known and numbers(known.Env) or {}
	return (n.TotalDPS or 0) + (n.TotalDot or 0) + (n.MinionCombinedDPS or 0)
end
local function find(names)
	local env = build.calcsTab.mainEnv
	rotation = {}
	for i, name in ipairs(names) do
		local best, exact
		for _, s in ipairs(env.player.activeSkillList) do
			local gem = s.activeEffect.srcInstance
			local same = s.activeEffect.grantedEffect.name == name
			if s.socketGroup and (same or not exact and gem and gem.nameSpec == name) then
				-- A gem can be in two groups, with other supports. The one that does more counts.
				local w = worth(s, env)
				if not best or same and not exact or w > best then
					best, exact = w, same
					rotation[i] = { group = s.socketGroup, gem = gem, id = s.activeEffect.grantedEffect.id }
				end
			end
		end
	end
end
-- `with` is what to change about the character, in the words of Path of Building's own comparison.
local function alone(r, with)
	local calcs, change = build.calcsTab.calcs, { weaponSet = r.group.usingSkillSet }
	for k, v in pairs(with) do change[k] = v end
	for n, g in ipairs(build.skillsTab.socketGroupList) do
		if g == r.group then change.mainSocketGroup = n end
	end
	-- Every skill starts afresh, as sharing a start between them gives other numbers for some.
	local env = calcs.initEnv(build, "CALCULATOR", change)
	env.triggerSourceCache = {}
	for _, s in ipairs(env.player.activeSkillList) do
		if s.socketGroup == r.group and s.activeEffect.srcInstance == r.gem and s.activeEffect.grantedEffect.id == r.id then
			env.player.mainSkill = s
			calcs.perform(env, true)
			return numbers(env)
		end
	end
end
local function each(with)
	with = with or {}
	local all, slot = {}, with.repSlotName
	for i, r in pairs(rotation) do
		-- What an item brings goes away with it.
		if not (slot and r.group.source and r.group.slot == slot) then
			local ok, n = pcall(alone, r, with)
			all[i] = ok and n or nil
		end
	end
	return all
end

-- Only settings about the fight, never the character's own or the enemy's numbers, and never text.
local settings
local function allowed(name, value)
	if not settings then
		settings = {}
		local part
		for _, o in ipairs(require("Modules.ConfigOptions")) do
			part = o.section or part
			if o.var and (part == "Skill Options" or part == "When In Combat" or part == "For Effective DPS") then settings[o.var] = o.type end
		end
	end
	local kind = settings[name]
	if type(value) == "boolean" then return kind == "check" end
	return type(value) == "number" and (kind == "count" or kind == "integer" or kind == "countAllowZero" or kind == "float")
end

local opened, changed, fresh, playing
local function play()
	local tab = build.itemsTab
	for name, slot in pairs(tab.slots) do
		if name:match("^Flask %d") then
			slot.active = playing.flasks
		elseif playing.charms and name:match("^Charm %d") then
			slot.active = true
		end
	end
	for name, value in pairs(playing.conditions) do
		if allowed(name, value) then build.configTab.input[name] = value end
	end
	build.configTab:BuildModList()
	settle()
	find(playing.skills)
end
-- `rough` is for when `play` follows, which settles again.
local function load(rough)
	collectgarbage() -- else the last build still counts while this one is made
	for tree in opened.xml:gmatch('treeVersion="([^"]*)"') do
		if not io.open("TreeData/" .. tree .. "/tree.lua") then error("this build has an older passive tree", 0) end
	end
	__mainObject__.main:SetMode("BUILD", false, "", opened.xml)
	frame()
	if not build.calcsTab or not build.calcsTab.mainOutput then error("this build could not be loaded", 0) end
	-- A save opens on the page it was left on, and each frame draws that page. Two of them show what `quick` leaves out.
	build.viewMode = "TREE"
	-- It leaves out passives it does not know without a word. Bonuses that only count at times would then be wrong unnoticed.
	-- Only the tree in use counts, because people keep others for later in the same save.
	local from = 1
	for _ = 1, build.treeTab.activeSpec do from = (opened.xml:find("<Spec%s", from) or #opened.xml) + 1 end
	local used = opened.xml:sub(from, opened.xml:find("<Spec%s", from))
	for list in used:gmatch('%snodes="([%d,%s]*)"') do
		for id in list:gmatch("%d+") do
			if not build.spec.tree.nodes[tonumber(id)] then error("this build has a newer passive tree", 0) end
		end
	end
	local saved = totals(settle(rough or next(opened.worn)))
	for slot, text in pairs(opened.worn) do
		-- An item it does not know keeps the one from the save.
		pcall(equip, text, slot)
	end
	if next(opened.worn) then settle(rough) end
	changed = false
	return saved
end

function bridge.open(xml, worn)
	opened, fresh, playing, rotation = { xml = xml, worn = worn }, true, nil, {}
	local ok, saved = pcall(load)
	if not ok then
		-- Else an item would be tried on whatever is left of it.
		opened, changed = nil, false
		error(saved, 0)
	end
	return saved
end

-- What Path of Building itself would write to a file now. The tests compare that with what the app wrote.
function bridge.saved()
	if not opened then error("no build is open", 0) end
	-- Only for the link to each tree, and the library that writes it is left out here.
	common.base64.encode = common.base64.encode or function() return "" end
	return build:SaveDB("test")
end

-- How the character is played, only after its numbers were compared with the save.
function bridge.play(skills, flasks, charms, conditions)
	if not opened then error("no build is open", 0) end
	-- What was switched on before has to go off again.
	if playing then load(true) end
	-- Many skills leave a lot behind. This keeps the most memory of a heavy build below 500 MB.
	collectgarbage()
	collectgarbage("setpause", 150)
	playing, fresh = { skills = skills, flasks = flasks, charms = charms, conditions = conditions }, true
	-- If this fails, the app starts over with only the skill of the save.
	play()
	return each()
end

local function skill()
	local s = build.calcsTab.mainEnv.player.mainSkill
	return s and s.activeEffect.grantedEffect.name or ""
end

bridge["try"] = function(slot, text, really)
	if not opened then error("no build is open", 0) end
	local name, before = skill(), totals(build.calcsTab.mainOutput)
	if really then
		changed = true
		equip(text, slot)
		local after = totals(settle(true)) -- `tidy` loads the build again
		-- An item that brings its own skill can move the choice to another one, which says nothing about this item.
		if skill() ~= name then after.DPS, after.PerUse, after.MinionCombinedDPS = nil, nil, nil end
		return name, before, after, each()
	end
	local calc = build.calcsTab:GetMiscCalculator()
	return name, before, totals(calc({ repSlotName = slot, repItem = item(text, slot) })), each({ repSlotName = slot, repItem = item(text, slot) })
end

-- A passive as it would be once it is taken. The tree itself stays as it is.
local function as_taken(node, set, picks, other)
	local spec, new = build.spec, nil
	if node.isAttribute and not node.alloc then
		local index = spec:GetAttributeIndexForNodeId(node.id, picks[node.id] or other) or 0
		if index > 0 then
			local was = spec.hashOverrides[node.id]
			spec:SwitchAttributeNode(node.id, index)
			new, spec.hashOverrides[node.id] = spec.hashOverrides[node.id], was
		end
	end
	new = new or copyTableSafe(node, true, true)
	-- These always count for both weapon sets.
	local both = node.ascendancyName or node.type == "Keystone" or node.type == "Socket" or node.containJewelSocket
	new.allocMode = both and 0 or set
	return new
end
local function way_to(node, set, list)
	local spec = build.spec
	if #list > 0 then
		local all, seen = { node }, { [node.id] = true }
		for _, id in ipairs(list) do
			local n = spec.nodes[id]
			if n and not n.alloc and not seen[id] then
				seen[id] = true
				table.insert(all, n)
			end
		end
		return all
	end
	if #node.intuitiveLeapLikesAffecting > 0 then return { node } end -- a jewel lets it be taken by itself
	local mode = spec.allocMode
	spec.allocMode = set
	local ok, path = pcall(spec.GetEffectiveAllocationPath, spec, node)
	spec.allocMode = mode
	if not ok or not path or #path == 0 then error("no way to this passive", 0) end
	return path
end
-- Every passive that is joined to a start, without going through `gone`.
local function joined(gone)
	local spec, seen, queue = build.spec, {}, {}
	for _, n in pairs(spec.allocNodes) do
		if n ~= gone and (n.type == "ClassStart" or n.type == "AscendClassStart" or n.isFreeAllocate) then
			seen[n] = true
			table.insert(queue, n)
		end
	end
	local i = 1
	while queue[i] do
		local n = queue[i]
		i = i + 1
		for _, other in ipairs(n.type == "Mastery" and {} or n.linked) do
			-- One for both weapon sets cannot hang on one for a single set.
			if other.alloc and other ~= gone and not seen[other] and spec:CanPathThroughAllocMode(other.allocMode or 0, n) then
				seen[other] = true
				table.insert(queue, other)
			end
		end
	end
	return seen
end
-- What goes when a passive is taken out. Path of Building's own list misses some when they form a circle.
local function hanging_on(node)
	local all, before, after = { [node] = true }, joined(), joined(node)
	for _, n in ipairs(node.depends) do all[n] = true end
	for n in pairs(before) do
		if not after[n] and #n.intuitiveLeapLikesAffecting == 0 then all[n] = true end
	end
	return all
end

-- Path of Building adds and removes passives in its own comparison, so nothing has to be put back after this.
function bridge.passive(id, set, picks, other, list)
	if not opened then error("no build is open", 0) end
	local node = build.spec.nodes[id]
	if not node then error("this passive is not known", 0) end
	if node.type == "ClassStart" or node.type == "AscendClassStart" then error("the tree begins here", 0) end
	local ids, add, remove = {}, {}, {}
	if node.alloc then
		for n in pairs(hanging_on(node)) do
			remove[n] = true
			table.insert(ids, n.id)
		end
	else
		if build.calcsTab.mainEnv.grantedPassives[id] then error("an item gives this passive", 0) end
		for _, n in ipairs(way_to(node, set, list)) do
			add[as_taken(n, set, picks, other)] = true
			-- One of a weapon set on the way then counts for both.
			if n.alloc then remove[n] = true end
			table.insert(ids, n.id)
		end
	end
	local with, calc = { addNodes = add, removeNodes = remove }, build.calcsTab:GetMiscCalculator()
	fresh = true
	return node.alloc == true, ids, skill(), totals(build.calcsTab.mainOutput), totals(calc(with)), each(with)
end

-- Runs after an answer is out, while nobody waits.
function bridge.tidy()
	if changed then
		load(playing)
		if playing then play() end
	elseif not fresh then
		return
	end
	fresh = false
	collectgarbage()
end
