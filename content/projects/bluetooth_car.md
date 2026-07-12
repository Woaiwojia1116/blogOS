---
title:      蓝牙小车项目
date:        2025-12-05
category:    Projects
summary:     基于 STM32 + HC-05 蓝牙模块的遥控小车。
tags:        [STM32, bluetooth, car]
author:      ysd
---

# 蓝牙小车项目

## 硬件

- STM32F103RCT6
- HC-05 蓝牙模块
- L298N 电机驱动

## 通信协议

自定义帧格式：`[HEAD][CMD][LEN][DATA][CHECKSUM]`
