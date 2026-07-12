---
title:       OLED 小游戏项目
date:        2026-01-20
category:    Projects
summary:     基于 STM32 + SSD1306 OLED 的贪吃蛇小游戏实现。
tags:        [STM32, OLED, game]
author:      ysd
---

# OLED 小游戏项目

## 硬件

- STM32F103C8T6
- SSD1306 128×64 OLED（I2C）

## 软件架构

- 状态机驱动
- 定时器中断刷新
- GPIO 按键扫描

## 关键实现

OLED 驱动使用 DMA + I2C 传输，避免阻塞主循环。
