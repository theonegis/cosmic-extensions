"""Short-lived data provider. The panel invokes this on a background task."""
import json
import os
import sys
import time
from datetime import datetime
from urllib.parse import urlencode
from urllib.request import Request, urlopen
from zoneinfo import ZoneInfo

APP = "io.github.CosmicWeather"


def request(url, **params):
    req = Request(url + "?" + urlencode(params), headers={"User-Agent": "CosmicWeather/0.1"})
    with urlopen(req, timeout=12) as response:
        return json.loads(response.read(2_000_000))


def search(query):
    data = request("https://geocoding-api.open-meteo.com/v1/search",
                   name=query.strip(), language="zh", count=8)
    return [dict(name=c["name"], area=" · ".join(dict.fromkeys(
                x for x in (c.get("admin1"), c.get("country")) if x and x != c["name"])),
                 country=c.get("country_code",""), province=c.get("admin1",""), lat=c["latitude"], lon=c["longitude"], zone=c.get("timezone", "UTC"))
            for c in data.get("results", [])]


def symbol(code, day=True):
    if code in (0, 1):
        return ("晴" if code == 0 else "晴间多云", "clear" if day else "clear-night")
    if code == 2:
        return "少云", "few-clouds" if day else "few-clouds-night"
    if code == 3:
        return "阴", "overcast"
    if code in (45, 48):
        return "雾", "fog"
    if code in (51, 53, 55, 56, 57):
        return "毛毛雨", "showers-scattered"
    if code in (61, 63, 65, 66, 67):
        return {61: "小雨", 63: "中雨", 65: "大雨"}.get(code, "冻雨"), "showers"
    if code in (71, 73, 75, 77, 85, 86):
        return "降雪", "snow"
    if code in (80, 81, 82):
        return "阵雨", "showers-scattered"
    if code in (95, 96, 99):
        return "雷雨", "storm"
    return "未知", "severe-alert"


def summarize(current, hours, days, source, limit=5):
    return dict(**current, hours=hours[:5], days=days[:limit], source=source, fetched=int(time.time()))


def open_meteo(city, limit=5):
    data = request("https://api.open-meteo.com/v1/forecast", latitude=city["lat"],
                   longitude=city["lon"], timezone="auto", forecast_days=limit,
                   current="temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m",
                   hourly="temperature_2m,weather_code,is_day",
                   daily="temperature_2m_max,temperature_2m_min,weather_code")
    c, h, d = data["current"], data["hourly"], data["daily"]
    desc, icon = symbol(c["weather_code"], c["is_day"])
    current = dict(temp=round(c["temperature_2m"]), desc=desc, icon=icon,
                   stamp=c["time"][5:].replace("T", " "),
                   metrics=f'体感 {round(c["apparent_temperature"])}°   湿度 {c["relative_humidity_2m"]}%   风速 {c["wind_speed_10m"]/3.6:.1f} m/s')
    hours = [dict(time=t[11:16], temp=round(temp), icon=symbol(code, day)[1])
             for t, temp, code, day in zip(h["time"], h["temperature_2m"], h["weather_code"], h["is_day"])
             if t > c["time"] and temp is not None]
    days = [dict(date=t[5:], low=round(low), high=round(high), icon=symbol(code)[1], desc=symbol(code)[0])
            for t, low, high, code in zip(d["time"], d["temperature_2m_min"], d["temperature_2m_max"], d["weather_code"])
            if low is not None and high is not None]
    if limit > 5:
        current["utc_offset_seconds"] = data.get("utc_offset_seconds")
    return summarize(current, hours, days, "Open-Meteo", limit)


def gweather(city, contact):
    import gi
    gi.require_version("GWeather", "4.0")
    from gi.repository import GWeather as G, GLib
    location = G.Location.new_detached(city["name"], None, city["lat"], city["lon"])
    info = G.Info.new(location)
    info.set_application_id(APP)
    info.set_contact_info(contact)
    info.set_enabled_providers(G.Provider.MET_NO)
    loop = GLib.MainLoop()
    info.connect("updated", lambda _: loop.quit())
    GLib.timeout_add_seconds(14, loop.quit)
    info.update()
    loop.run()
    zone = ZoneInfo(city["zone"])
    unit = G.TemperatureUnit.CENTIGRADE

    def point(item):
        ok, temp = item.get_value_temp(unit)
        valid, ts = item.get_value_update()
        if not ok or not valid:
            raise ValueError("No temperature")
        icon = (item.get_symbolic_icon_name() or "weather-overcast-symbolic").removeprefix("weather-").removesuffix("-symbolic")
        desc = {"clear": "晴", "few-clouds": "少云", "overcast": "阴", "showers": "雨",
                "showers-scattered": "阵雨", "snow": "雪", "fog": "雾", "storm": "雷雨"}.get(icon.removesuffix("-night"), "多云")
        return datetime.fromtimestamp(ts, zone), round(temp), icon, desc

    now, temp, icon, desc = point(info)
    metrics = []
    valid, feel = info.get_value_apparent(unit)
    if valid:
        metrics.append(f"体感 {round(feel)}°")
    valid, wind, _ = info.get_value_wind(G.SpeedUnit.MS)
    if valid:
        metrics.append(f"风速 {wind:.1f} m/s")
    current = dict(temp=temp, desc=desc, icon=icon, stamp=now.strftime("%m-%d %H:%M"), metrics="   ".join(metrics))
    hours, groups = [], {}
    for item in info.get_forecast_list():
        if not item.is_valid():
            continue
        date, temp, icon, desc = point(item)
        if date > now:
            hours.append(dict(time=date.strftime("%H:%M"), temp=temp, icon=icon))
        if date.date() >= now.date():
            groups.setdefault(date.strftime("%m-%d"), []).append((date.hour, temp, icon, desc))
    days = []
    for date, points in groups.items():
        _, _, icon, desc = min(points, key=lambda p: abs(p[0]-12))
        temps = [p[1] for p in points]
        days.append(dict(date=date, icon=icon, desc=desc, low=min(temps), high=max(temps)))
    return summarize(current, hours, days, "MET Norway · libgweather")


def chinese_icon(text, clock="12:00", sunrise="06:00", sunset="18:00"):
    for token, icon in [("雷", "storm"), ("雪", "snow"), ("雨", "showers"),
                        ("雾", "fog"), ("霾", "fog"), ("阴", "overcast")]:
        if token in text:
            return icon
    icon = "clear" if text == "晴" else "few-clouds"
    return icon if sunrise <= clock < sunset else icon + "-night"


def uapi(city):
    name = city["name"].strip()
    if not name:
        raise ValueError("City required")
    data = request("https://uapis.cn/api/v1/misc/weather", city=name,
                   extended="true", forecast="true", hourly="true")
    if data["city"].removesuffix("市") != name.removesuffix("市"):
        raise ValueError("Different city")
    if city["province"] and data["province"].rstrip("省市") != city["province"].rstrip("省市"):
        raise ValueError("Different province")
    stamp = data["report_time"]
    daily = data.get("forecast", [])
    sun = {d["date"]: (d.get("sunrise") or "06:00", d.get("sunset") or "18:00") for d in daily}

    def icon(description, timestamp):
        return chinese_icon(description, timestamp[11:16], *sun.get(timestamp[:10], ()))

    metrics = []
    for key, fmt in [("feels_like", "体感 {}°"), ("humidity", "湿度 {}%"), ("aqi", "AQI {}")]:
        if data.get(key) is not None:
            metrics.append(fmt.format(data[key]))
    current = dict(temp=round(data["temperature"]), icon=icon(data["weather"], stamp),
                   stamp=stamp[5:16], desc=data["weather"], metrics="   ".join(metrics))
    hours = [dict(time=h["time"][11:16], temp=round(h["temperature"]), icon=icon(h["weather"], h["time"]))
             for h in data.get("hourly_forecast", []) if h["time"] > stamp]
    days = [dict(date=d["date"][5:], low=round(d["temp_min"]), high=round(d["temp_max"]),
                 icon=chinese_icon(d["weather_day"]), desc=d["weather_day"]) for d in daily]
    return summarize(current, hours, days, "UApi")


def forecast(city):
    contact = os.getenv("COSMIC_WEATHER_CONTACT", "").strip()
    if contact:
        try:
            return gweather(city, contact)
        except Exception as error:
            print("GWeather:", error, file=sys.stderr)
    if city["country"] == "CN":
        try:
            return uapi(city)
        except Exception as error:
            print("UApi:", error, file=sys.stderr)
    return open_meteo(city)


if __name__ == "__main__":
    op, value = sys.argv[1:]
    if op == "desktop":
        print(json.dumps(open_meteo(json.loads(value), limit=6)))
        sys.exit(0)
    print(json.dumps(search(value) if op == "search" else forecast(json.loads(value))))
