import os
import unittest
from unittest.mock import patch
from src import weather

CITY = dict(name="上海", country="CN", province="上海市", lat=31.22, lon=121.45)


class WeatherTest(unittest.TestCase):
    def test_hourly_and_sunset(self):
        response = dict(city="上海", province="上海市", report_time="2026-12-28 21:00:00",
                        temperature=4, weather="晴", humidity=49, aqi=65,
                        hourly_forecast=[dict(time=f"2026-12-28 {h}:00:00", temperature=3, weather="雨")
                                         for h in [20, 21, 22]])
        with patch.object(weather, "request", return_value=response):
            result = weather.uapi(CITY)
        self.assertEqual(result["icon"], "clear-night")
        self.assertEqual(result["hours"], [dict(time="22:00", temp=3, icon="showers")])
        self.assertIn("AQI 65", result["metrics"])

    @patch.dict(os.environ, {"COSMIC_WEATHER_CONTACT": ""})
    @patch.object(weather, "open_meteo", return_value="fallback")
    def test_quota_and_wrong_province(self, fallback):
        for data in ({"code": "QUOTA_EXCEEDED"}, {"city": "上海", "province": "其他省"}):
            with patch.object(weather, "request", return_value=data):
                self.assertEqual(weather.forecast(CITY), "fallback")
        self.assertEqual(fallback.call_count, 2)

    @patch.dict(os.environ, {"COSMIC_WEATHER_CONTACT": ""})
    def test_international(self):
        with patch.object(weather, "uapi") as primary, patch.object(weather, "open_meteo") as other:
            weather.forecast(dict(CITY, country="JP"))
        primary.assert_not_called()
        other.assert_called_once()

    def test_chinese_city(self):
        payload = {"results": [dict(name="北京", admin1="北京市", country_code="CN",
                                    latitude=39.9, longitude=116.4, timezone="Asia/Shanghai")]}
        with patch.object(weather, "request", return_value=payload) as api:
            city = weather.search(" 北京 ")[0]
        self.assertEqual(api.call_args.kwargs["name"], "北京")
        self.assertEqual(city["province"], "北京市")
