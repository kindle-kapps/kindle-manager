--[[--
Tienda de Apps: lista las apps del repositorio kindle-kapps/koreader-apps y las instala.

Descubrimiento: el repositorio publica un índice, apps.json (lo genera
tools/build_index.py), con el nombre, la descripción, la versión, el autor, el
icono y la lista de archivos (con su tamaño) de cada app. Cada archivo se baja
suelto de raw.githubusercontent.com, así que no hace falta descomprimir nada.

Instalación sin carpetas a medias: se descarga todo en plugins/.kapps_tmp_<app>,
se comprueban los tamaños y que los .lua compilan, y solo entonces se mueve a
plugins/<app>.koplugin (la versión anterior se aparta y se borra al final).
La red solo se usa cuando el usuario abre esta pantalla.
--]]--

local Blitbuffer = require("ffi/blitbuffer")
local Button = require("ui/widget/button")
local CenterContainer = require("ui/widget/container/centercontainer")
local DataStorage = require("datastorage")
local Device = require("device")
local Font = require("ui/font")
local FrameContainer = require("ui/widget/container/framecontainer")
local Geom = require("ui/geometry")
local GestureRange = require("ui/gesturerange")
local HorizontalGroup = require("ui/widget/horizontalgroup")
local HorizontalSpan = require("ui/widget/horizontalspan")
local IconButton = require("ui/widget/iconbutton")
local ImageWidget = require("ui/widget/imagewidget")
local InfoMessage = require("ui/widget/infomessage")
local InputContainer = require("ui/widget/container/inputcontainer")
local LeftContainer = require("ui/widget/container/leftcontainer")
local NetworkMgr = require("ui/network/manager")
local OverlapGroup = require("ui/widget/overlapgroup")
local RightContainer = require("ui/widget/container/rightcontainer")
local Size = require("ui/size")
local TextBoxWidget = require("ui/widget/textboxwidget")
local TextWidget = require("ui/widget/textwidget")
local UIManager = require("ui/uimanager")
local VerticalGroup = require("ui/widget/verticalgroup")
local VerticalSpan = require("ui/widget/verticalspan")
local ffiUtil = require("ffi/util")
local http = require("socket.http")
local json = require("json")
local lfs = require("libs/libkoreader-lfs")
local logger = require("logger")
local ltn12 = require("ltn12")
local socket = require("socket")
local socketutil = require("socketutil")
local Screen = Device.screen

local EN = require("kapps_en")
local function isSpanish()
    local pref = G_reader_settings:readSetting("kapps_language") or "auto"
    if pref == "es" or pref == "en" then return pref == "es" end
    local lang = G_reader_settings:readSetting("language") or "en"
    return lang:sub(1, 2) == "es"
end
-- Translate a Spanish source string; unknown strings are returned as they are.
local function _(s)
    if isSpanish() then return s end
    return EN[s] or s
end

local SCREEN_NAME = "kapps_store_screen"
local REPO = "kindle-kapps/koreader-apps"
local RAW = "https://raw.githubusercontent.com/" .. REPO .. "/main/"
local ICON_CACHE = DataStorage:getDataDir() .. "/cache/kapps_store"

-- ── Red ───────────────────────────────────────────────────────────────────

-- Devuelve el cuerpo o nil y un mensaje de error para el usuario.
local function fetch(url)
    local sink = {}
    socketutil:set_timeout(10, 30)
    local code, headers = socket.skip(1, http.request{
        url = url, method = "GET", sink = ltn12.sink.table(sink),
    })
    socketutil:reset_timeout()
    if code == 200 and headers then return table.concat(sink) end
    logger.warn("kapps store: descarga fallida", url, code)
    if code == 403 or code == 429 then
        return nil, _("GitHub está limitando las descargas. Prueba de nuevo en unos minutos.")
    elseif type(code) ~= "number" then
        return nil, _("No se pudo conectar con GitHub. Comprueba la wifi.")
    end
    return nil, string.format(_("La descarga ha fallado (error %d)."), code)
end

local function withMessage(text, fn)
    local msg = InfoMessage:new{ text = text }
    UIManager:show(msg)
    UIManager:forceRePaint()
    local ok, a, b = pcall(fn, msg)
    UIManager:close(msg)
    if not ok then
        logger.err("kapps store:", a)
        return nil, _("Ha ocurrido un error inesperado.")
    end
    return a, b
end

-- ── Datos ─────────────────────────────────────────────────────────────────

local function versionNewer(a, b)
    local pa, pb = {}, {}
    for n in tostring(a or ""):gmatch("%d+") do pa[#pa + 1] = tonumber(n) end
    for n in tostring(b or ""):gmatch("%d+") do pb[#pb + 1] = tonumber(n) end
    for i = 1, math.max(#pa, #pb) do
        local x, y = pa[i] or 0, pb[i] or 0
        if x ~= y then return x > y end
    end
    return false
end

local function title(app)
    if not isSpanish() and app.name_en and app.name_en ~= "" then return app.name_en end
    return app.name or app.id
end

local function description(app)
    if not isSpanish() and app.description_en and app.description_en ~= "" then return app.description_en end
    return app.description or ""
end

-- Rutas del índice: solo relativas, sin "..", con caracteres seguros.
local function safePath(p)
    return type(p) == "string" and p:match("^[%w_%-][%w_%-%./]*$") and not p:find("%.%.")
end

local function validEntry(app)
    if app == nil then return false end
    local ok = type(app) == "table" and type(app.id) == "string" and app.id:match("^[%w_]+$")
        and type(app.files) == "table" and #app.files > 0
    if ok then
        for _j, f in ipairs(app.files) do
            if not (type(f) == "table" and safePath(f.path) and type(f.size) == "number") then ok = false end
        end
    end
    if not ok then logger.warn("kapps store: entrada no válida en apps.json") end
    return ok
end

-- Devuelve la lista para mostrar: el lanzador primero, si viene en el índice.
local function validIndex(data)
    if type(data) ~= "table" or type(data.apps) ~= "table" then return nil end
    local apps = {}
    if validEntry(data.launcher) and data.launcher.id == "kapps" then
        data.launcher.is_launcher = true
        apps[1] = data.launcher
    end
    for _k, app in ipairs(data.apps) do
        if validEntry(app) and app.id ~= "kapps" then apps[#apps + 1] = app end
    end
    return apps
end

local function mkdirs(path)
    local acc = ""
    for part in path:gmatch("[^/]+") do
        acc = (acc == "" and (path:sub(1, 1) == "/" and "/" or "") or acc .. "/") .. part
        if not lfs.attributes(acc, "mode") then lfs.mkdir(acc) end
    end
    return lfs.attributes(path, "mode") == "directory"
end

local function writeFile(path, data)
    local f = io.open(path, "wb")
    if not f then return false end
    local ok = f:write(data)
    f:close()
    return ok and true or false
end

local function removeDir(path)
    if lfs.attributes(path, "mode") then pcall(ffiUtil.purgeDir, path) end
end

-- ── Instalación ───────────────────────────────────────────────────────────

-- Baja la app a una carpeta temporal, la comprueba y la mueve a su sitio.
-- Devuelve true o nil y un mensaje de error.
local function installApp(app, plugins_dir, target, progress)
    local tmp = plugins_dir .. "/.kapps_tmp_" .. app.id
    local old = plugins_dir .. "/.kapps_old_" .. app.id
    removeDir(tmp)
    removeDir(old)
    if not mkdirs(tmp) then return nil, _("No se pudo escribir en la carpeta de plugins.") end
    local function fail(msg)
        removeDir(tmp)
        return nil, msg
    end
    for i, f in ipairs(app.files) do
        progress(i, #app.files)
        local body, err = fetch(RAW .. app.id .. ".koplugin/" .. f.path)
        if not body then return fail(err) end
        if #body ~= f.size then
            logger.warn("kapps store: tamaño distinto", f.path, #body, f.size)
            return fail(_("Un archivo ha llegado incompleto. Prueba de nuevo."))
        end
        local dest = tmp .. "/" .. f.path
        local dir = dest:match("^(.*)/[^/]+$")
        if not (mkdirs(dir) and writeFile(dest, body)) then
            return fail(_("No se pudo escribir en la carpeta de plugins."))
        end
    end
    -- Verificar: los .lua compilan y _meta.lua describe una app.
    for _k, f in ipairs(app.files) do
        if f.path:match("%.lua$") and not loadfile(tmp .. "/" .. f.path) then
            return fail(_("La app descargada está dañada. Prueba de nuevo."))
        end
    end
    local ok, meta = pcall(dofile, tmp .. "/_meta.lua")
    if not (ok and type(meta) == "table" and (meta.kapp or app.is_launcher)) then
        return fail(_("La app descargada está dañada. Prueba de nuevo."))
    end
    -- Mover: apartar la versión anterior, colocar la nueva y borrar la anterior.
    if lfs.attributes(target, "mode") and not os.rename(target, old) then
        return fail(_("No se pudo reemplazar la versión instalada."))
    end
    if not os.rename(tmp, target) then
        if lfs.attributes(old, "mode") then os.rename(old, target) end
        return fail(_("No se pudo escribir en la carpeta de plugins."))
    end
    removeDir(old)
    return true
end

-- ── Pantalla ──────────────────────────────────────────────────────────────

local StoreScreen = InputContainer:extend{
    name = SCREEN_NAME,
    covers_fullscreen = true,
    launcher = nil,     -- instancia de KApps
    scan = nil,         -- función que devuelve las apps instaladas
    on_close = nil,
}

function StoreScreen:init()
    self.dimen = Geom:new{ x = 0, y = 0, w = Screen:getWidth(), h = Screen:getHeight() }
    if Device:hasKeys() then
        self.key_events.Close = { { Device.input.group.Back } }
    end
    self.ges_events.Swipe = { GestureRange:new{ ges = "swipe", range = function() return self.dimen end } }
    self.page = 1
    self.apps = nil
    self.status = _("Conectando con GitHub…")
    self.body = FrameContainer:new{
        padding = 0, bordersize = 0, margin = 0,
        background = Blitbuffer.COLOR_WHITE,
        self:build(),
    }
    self[1] = self.body
    UIManager:nextTick(function() self:load() end)
end

function StoreScreen:contentHeight()
    if self.launcher.with_bars then
        local ok, UI = pcall(require, "infra/sui_core")
        if ok and UI.getContentHeight then return UI.getContentHeight() end
    end
    return Screen:getHeight()
end

function StoreScreen:refresh()
    self.body[1] = self:build()
    UIManager:setDirty(self, "ui")
end

function StoreScreen:load()
    local ran = false
    NetworkMgr:runWhenOnline(function()
        ran = true
        local apps, err = withMessage(_("Buscando apps…"), function()
            local body, e = fetch(RAW .. "apps.json")
            if not body then return nil, e end
            local ok, data = pcall(json.decode, body)
            local list = ok and validIndex(data)
            if not list then return nil, _("La lista de apps no es válida. Prueba más tarde.") end
            -- Iconos de las apps (pequeños), guardados en caché.
            mkdirs(ICON_CACHE)
            for _k, app in ipairs(list) do
                if app.icon and safePath(app.icon) and app.icon:match("%.svg$") then
                    local file = ICON_CACHE .. "/" .. app.id .. ".svg"
                    local svg = fetch(RAW .. app.id .. ".koplugin/" .. app.icon)
                    if svg and writeFile(file, svg) then app.icon_file = file end
                end
            end
            return list
        end)
        self.apps = apps
        self.status = err
        self:refresh()
    end)
    if not ran then
        self.status = _("Hace falta wifi para ver las apps disponibles.")
        self:refresh()
    end
end

function StoreScreen:pluginsDir()
    return self.launcher.path:match("^(.*)/[^/]+$")
end

function StoreScreen:install(app, installed)
    local target = installed and installed.dir or (self:pluginsDir() .. "/" .. app.id .. ".koplugin")
    local plugins_dir = target:match("^(.*)/[^/]+$")
    NetworkMgr:runWhenOnline(function()
        local msg
        local ok, err = withMessage(string.format(_("Instalando «%s»…"), title(app)), function(first)
            msg = first
            return installApp(app, plugins_dir, target, function(i, n)
                UIManager:close(msg)
                msg = InfoMessage:new{ text = string.format(_("Instalando «%s»… %d/%d"), title(app), i, n) }
                UIManager:show(msg)
                UIManager:forceRePaint()
            end)
        end)
        if msg then UIManager:close(msg) end
        self:refresh()
        if not ok then
            UIManager:show(InfoMessage:new{
                text = string.format(_("No se pudo instalar «%s».\n\n%s"), title(app), err or ""),
            })
            return
        end
        UIManager:askForRestart(string.format(_("«%s» se ha instalado. Reinicia KOReader para usarla."), title(app)))
    end)
end

function StoreScreen:buildCard(app, installed, w, h)
    local pad = Screen:scaleBySize(10)
    local icon_sz = Screen:scaleBySize(48)
    local btn_w = Screen:scaleBySize(120)
    local text_w = w - 2 * pad - 2 * Size.border.thin - icon_sz - btn_w - 2 * pad

    local by = {}
    local update = installed and installed.version and versionNewer(app.version, installed.version)
    if update then by[#by + 1] = "v" .. installed.version .. " → v" .. app.version
    elseif app.version then by[#by + 1] = "v" .. app.version end
    if app.author then by[#by + 1] = string.format(_("por %s"), app.author) end
    local state, action
    if update then
        state = _("Actualización disponible")
        action = _("Actualizar")
    elseif installed then
        state = _("Instalada")
    else
        action = _("Instalar")
    end
    if state then by[#by + 1] = state end

    local icon = installed and installed.icon or app.icon_file or (self.launcher.path .. "/icons/app.svg")
    local right
    if action then
        right = Button:new{
            text = action, width = btn_w,
            bordersize = Size.border.thick, radius = Size.radius.button,
            text_font_size = 16, text_font_bold = true,
            callback = function() self:install(app, installed) end,
        }
    else
        right = TextWidget:new{
            text = "✓", face = Font:getFace("cfont", 22),
            fgcolor = Blitbuffer.COLOR_DARK_GRAY,
        }
    end
    local inner_h = h - 2 * pad - 2 * Size.border.thin
    local info = VerticalGroup:new{
        align = "left",
        TextWidget:new{ text = title(app), face = Font:getFace("cfont", 19), bold = true, max_width = text_w },
        VerticalSpan:new{ width = Screen:scaleBySize(2) },
        TextBoxWidget:new{
            text = table.concat(by, " · "), face = Font:getFace("x_smallinfofont"),
            fgcolor = Blitbuffer.COLOR_DARK_GRAY, width = text_w,
            height = Screen:scaleBySize(48), height_adjust = true, height_overflow_show_ellipsis = true,
        },
        VerticalSpan:new{ width = Screen:scaleBySize(4) },
    }
    local desc_h = math.max(Screen:scaleBySize(20), inner_h - info:getSize().h)
    info = VerticalGroup:new{
        align = "left",
        info,
        TextBoxWidget:new{
            text = description(app), face = Font:getFace("cfont", 15), width = text_w,
            height = desc_h, height_overflow_show_ellipsis = true,
        },
    }
    return FrameContainer:new{
        width = w, height = h,
        padding = pad, margin = 0,
        bordersize = Size.border.thin, color = Blitbuffer.COLOR_GRAY,
        radius = Size.radius.window,
        background = Blitbuffer.COLOR_WHITE,
        HorizontalGroup:new{
            align = "top",
            ImageWidget:new{
                file = icon, width = icon_sz, height = icon_sz, is_icon = true, alpha = true,
            },
            HorizontalSpan:new{ width = pad },
            info,
            HorizontalSpan:new{ width = pad },
            CenterContainer:new{ dimen = Geom:new{ w = btn_w, h = inner_h }, right },
        },
    }
end

function StoreScreen:build()
    local w, h = Screen:getWidth(), self:contentHeight()
    local side = Screen:scaleBySize(16)
    local inner_w = w - 2 * side
    local installed = {}
    for _k, a in ipairs(self.scan()) do installed[a.name] = a end
    -- El propio lanzador no es una app de la cuadrícula: leer su versión aparte.
    local ok_meta, meta = pcall(dofile, self.launcher.path .. "/_meta.lua")
    installed.kapps = {
        dir = self.launcher.path,
        version = ok_meta and type(meta) == "table" and meta.kapp_version or "0",
        icon = self.launcher.path .. "/icons/apps.svg",
    }
    local count = self.apps and #self.apps or 0
    if self.apps and self.apps[1] and self.apps[1].is_launcher then count = count - 1 end

    local icon_sz = Screen:scaleBySize(34)
    local header_h = Screen:scaleBySize(64)
    local subtitle = self.apps
        and (count == 1 and _("1 app disponible") or string.format(_("%d apps disponibles"), count))
        or string.format(_("Desde %s"), REPO)
    local header = OverlapGroup:new{
        dimen = Geom:new{ w = inner_w, h = header_h },
        LeftContainer:new{
            dimen = Geom:new{ w = inner_w, h = header_h },
            VerticalGroup:new{
                align = "left",
                TextWidget:new{ text = _("Añadir apps"), face = Font:getFace("cfont", 28), bold = true },
                TextWidget:new{ text = subtitle, face = Font:getFace("cfont", 15), fgcolor = Blitbuffer.COLOR_DARK_GRAY },
            },
        },
        RightContainer:new{
            dimen = Geom:new{ w = inner_w, h = header_h },
            IconButton:new{
                icon = "close", width = icon_sz, height = icon_sz,
                padding = Size.padding.default,
                callback = function() self:onClose() end,
            },
        },
    }
    local top = VerticalGroup:new{
        align = "left",
        VerticalSpan:new{ width = Screen:scaleBySize(6) },
        header,
        VerticalSpan:new{ width = Screen:scaleBySize(10) },
    }
    local footer_h = Screen:scaleBySize(54)
    local list_h = h - top:getSize().h - footer_h

    local list = VerticalGroup:new{ align = "left" }
    local pages = 1
    if not self.apps then
        local msg = self.status or ""
        local box = VerticalGroup:new{
            align = "center",
            TextBoxWidget:new{
                text = msg, face = Font:getFace("cfont", 18),
                width = math.floor(inner_w * 0.85), alignment = "center",
            },
        }
        if self.status ~= _("Conectando con GitHub…") then
            box = VerticalGroup:new{
                align = "center",
                box,
                VerticalSpan:new{ width = Screen:scaleBySize(16) },
                Button:new{
                    text = _("Reintentar"), width = Screen:scaleBySize(180),
                    radius = Size.radius.button, text_font_size = 16,
                    callback = function() self:load() end,
                },
            }
        end
        list[1] = CenterContainer:new{ dimen = Geom:new{ w = inner_w, h = list_h }, box }
    elseif #self.apps == 0 then
        list[1] = CenterContainer:new{
            dimen = Geom:new{ w = inner_w, h = list_h },
            TextWidget:new{ text = _("No hay apps disponibles."), face = Font:getFace("cfont", 18) },
        }
    else
        local gap = Screen:scaleBySize(8)
        local card_h = Screen:scaleBySize(150)
        local per_page = math.max(1, math.floor((list_h + gap) / (card_h + gap)))
        pages = math.max(1, math.ceil(#self.apps / per_page))
        self.page = math.min(math.max(1, self.page), pages)
        local first = (self.page - 1) * per_page + 1
        for i = first, math.min(#self.apps, first + per_page - 1) do
            if i > first then list[#list + 1] = VerticalSpan:new{ width = gap } end
            local app = self.apps[i]
            list[#list + 1] = self:buildCard(app, installed[app.id], inner_w, card_h)
        end
    end
    self.pages = pages

    local footer
    if pages > 1 then
        local nav_w = Screen:scaleBySize(64)
        footer = HorizontalGroup:new{
            Button:new{
                text = "‹", width = nav_w, bordersize = 0, text_font_size = 26,
                enabled = self.page > 1,
                callback = function() self:goPage(-1) end,
            },
            TextWidget:new{ text = string.format("  %d / %d  ", self.page, pages), face = Font:getFace("smallinfofont") },
            Button:new{
                text = "›", width = nav_w, bordersize = 0, text_font_size = 26,
                enabled = self.page < pages,
                callback = function() self:goPage(1) end,
            },
        }
    else
        footer = TextWidget:new{
            text = self.apps and _("Tras instalar o actualizar, reinicia KOReader") or " ",
            face = Font:getFace("x_smallinfofont"), fgcolor = Blitbuffer.COLOR_DARK_GRAY,
        }
    end

    return FrameContainer:new{
        width = w, height = h,
        padding = 0, padding_left = side, padding_right = side,
        bordersize = 0, margin = 0,
        background = Blitbuffer.COLOR_WHITE,
        VerticalGroup:new{
            align = "left",
            top,
            list,
            VerticalSpan:new{ width = math.max(0, list_h - list:getSize().h) },
            CenterContainer:new{ dimen = Geom:new{ w = inner_w, h = footer_h }, footer },
        },
    }
end

function StoreScreen:goPage(delta)
    local p = math.min(math.max(1, self.page + delta), self.pages or 1)
    if p ~= self.page then
        self.page = p
        self:refresh()
    end
end

function StoreScreen:onSwipe(_arg, ges)
    if ges.direction == "west" then self:goPage(1); return true end
    if ges.direction == "east" then self:goPage(-1); return true end
end

function StoreScreen:onClose()
    UIManager:close(self)
    if self.on_close then self.on_close() end
    return true
end

return StoreScreen
