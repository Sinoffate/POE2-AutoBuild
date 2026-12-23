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

-- Some builds only settle the second time, when one part feeds back into another.
local function settle()
	for _ = 1, 2 do
		build.buildFlag = true
		frame()
	end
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

local opened, changed, fresh
local function load()
	collectgarbage() -- else the last build still counts while this one is made
	for tree in opened.xml:gmatch('treeVersion="([^"]*)"') do
		if not io.open("TreeData/" .. tree .. "/tree.lua") then error("this build has an older passive tree", 0) end
	end
	__mainObject__.main:SetMode("BUILD", false, "", opened.xml)
	frame()
	if not build.calcsTab or not build.calcsTab.mainOutput then error("this build could not be loaded", 0) end
	local saved = totals(settle())
	for slot, text in pairs(opened.worn) do
		-- An item it does not know keeps the one from the save.
		pcall(equip, text, slot)
	end
	if next(opened.worn) then settle() end
	changed = false
	return saved
end

function bridge.open(xml, worn)
	opened, fresh = { xml = xml, worn = worn }, true
	local ok, saved = pcall(load)
	if not ok then
		-- Else an item would be tried on whatever is left of it.
		opened, changed = nil, false
		error(saved, 0)
	end
	return saved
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
		local after = totals(settle())
		-- An item that brings its own skill can move the choice to another one, which says nothing about this item.
		if skill() ~= name then after.DPS, after.PerUse, after.MinionCombinedDPS = nil, nil, nil end
		return name, before, after
	end
	local calc = build.calcsTab:GetMiscCalculator()
	return name, before, totals(calc({ repSlotName = slot, repItem = item(text, slot) }))
end

-- Runs after an answer is out, while nobody waits.
function bridge.tidy()
	if changed then
		load()
	elseif not fresh then
		return
	end
	fresh = false
	collectgarbage()
end
