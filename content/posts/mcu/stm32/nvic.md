---
title:       STM32 NVIC 中断优先级配置
date:        2026-04-15
category:    MCU
summary:     梳理 NVIC 优先级分组、抢占优先级与子优先级的配置方法。
tags:        [STM32, NVIC, interrupt]
author:      ysd
---

# STM32 NVIC 中断优先级配置

## 优先级分组

STM32 使用 4 位优先级寄存器，支持 5 种分组方式：

| Group | Preemption bits | Sub bits |
|-------|----------------|----------|
| 0     | 0              | 4        |
| 1     | 1              | 3        |
| ...   | ...            | ...      |

## 配置步骤

1. 设置优先级分组（`NVIC_PriorityGroupConfig`）
2. 配置具体中断通道的抢占/子优先级
3. 使能中断通道
