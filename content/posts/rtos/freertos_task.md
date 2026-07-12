---
title:       FreeRTOS 任务管理
date:        2026-03-10
category:    RTOS
summary:     分析 FreeRTOS 任务创建、调度与删除的核心流程。
tags:        [FreeRTOS, task, scheduler]
author:      ysd
---

# FreeRTOS 任务管理

## 任务控制块（TCB）

每个任务对应一个 TCB，包含栈指针、优先级、状态等。

## 任务切换

`taskYIELD()` 触发 PendSV 异常，进入上下文切换。

## 常用 API

- `xTaskCreate()` — 创建任务
- `vTaskDelete()` — 删除任务
- `vTaskDelay()` — 相对延时
- `vTaskDelayUntil()` — 绝对延时
